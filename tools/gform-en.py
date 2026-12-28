#!/usr/bin/env python3
"""Rewrites the Portuguese names of .gform screens (tags, attributes, values) in English, the
base of the format (glove-layout's vocab.rs is the table). Reads files (or stdin) and writes them
in place (or to stdout). Only the words of the format change: texts, ids and numbers stay."""
import re, sys, os

HERE = os.path.dirname(os.path.abspath(__file__))
VOCAB = open(os.path.join(HERE, '..', 'crates', 'layout', 'src', 'vocab.rs')).read()

def table(name):
    body = VOCAB.split(f'pub const {name}')[1] if f'pub const {name}' in VOCAB else VOCAB.split(f'const {name}')[1]
    body = body.split('];')[0]
    return dict(re.findall(r'\("([^"]+)", "([^"]+)"\)', body))

TAGS, ATTRS, WORDS, PIECES = table('TAG_ALIASES'), table('ATTR_ALIASES'), table('WORDS'), table('PIECES')
SIDE_PIECES = {k: v for k, v in PIECES.items() if k not in ('margem-se-sumir', 'margem', 'recuo')}

def attr(n):
    if n in ATTRS: return ATTRS[n]
    for pt in ('margem-se-sumir', 'margem', 'recuo'):
        if n.startswith(pt + '-'):
            rest = n[len(pt) + 1:]
            return PIECES[pt] + '-' + SIDE_PIECES.get(rest, rest)
    return n

def value(a, v):
    if a in ('top', 'bottom', 'start', 'end', 'left', 'right', 'baseline'):
        who, dot, side = v.partition('.')
        who = 'parent' if who.strip() == 'pai' else who
        return who + (dot + WORDS.get(side.strip(), side) if dot else '')
    if a in ('width', 'height', 'visible', 'enabled', 'bold', 'default', 'checked', 'resizable', 'wrap', 'chain-h', 'chain-v', 'side'):
        return WORDS.get(v.strip(), v)
    if a in ('gravity', 'align'):
        return ' '.join(WORDS.get(t, t) for t in re.split(r'[| ,]+', v) if t)
    if a == 'color' and v.startswith('tema.'):
        return 'theme.' + {'acento': 'accent', 'texto': 'text', 'texto-apagado': 'text-dim'}.get(v[5:], v[5:])
    return v

def tag_sub(m):
    close, name, rest = m.group(1), m.group(2), m.group(3)
    name = TAGS.get(name, name)
    def one(a):
        raw = a.group(1)
        # The old `margem` of <tela> and <painel> was their padding.
        k = raw.replace('margem', 'padding', 1) if name in ('screen', 'panel') and raw in ('margem', 'margem-h', 'margem-v', 'margin', 'margin-h', 'margin-v') else attr(raw)
        return f'{k}{a.group(2)}"{value(k, a.group(3))}"'
    rest = re.sub(r'([A-Za-z][\w-]*)(\s*=\s*)"([^"]*)"', one, rest)
    return f'<{close}{name}{rest}'

def convert(s):
    # Not inside comments.
    parts = re.split(r'(<!--.*?-->)', s, flags=re.S)
    return ''.join(p if p.startswith('<!--') else re.sub(r'<(/?)([A-Za-z][\w-]*)([^<>]*)', tag_sub, p) for p in parts)

if __name__ == '__main__':
    if len(sys.argv) == 1:
        sys.stdout.write(convert(sys.stdin.read()))
    for f in sys.argv[1:]:
        t = open(f).read()
        n = convert(t)
        if n != t:
            open(f, 'w').write(n)
            print('converted', f)
