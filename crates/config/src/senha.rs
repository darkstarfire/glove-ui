//! A janela de senha de administrador para os apps que rodam um comando com o sudo.
//!
//! Quem pergunta a senha é o `glove-auth` (o mesmo programa do agente do polkit), numa
//! janela própria: `glove-auth --sudo`, com o que vai ser feito em GLOVE_AUTH_MESSAGE.
//! Ele confere a senha com o próprio sudo, mostra o erro ali mesmo e só então a escreve
//! na saída. O app continua como antes: passa a senha ao `sudo -S` do comando dele.

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, TryRecvError};

/// Um pedido de senha aberto (a janela do glove-auth).
pub struct Pedido {
    child: Child,
}

/// Um formulário de senha na janela do glove-auth (`glove-auth --fields`): a senha de
/// uma rede, trocar a senha da conta ou do chaveiro. A janela não confere nada; os
/// valores voltam para quem pediu.
pub struct Formulario<'a> {
    pub titulo: &'a str,
    pub mensagem: &'a str,
    /// (rótulo, esconde o que é digitado).
    pub campos: &'a [(&'a str, bool)],
    pub botao: &'a str,
    /// Nome do ícone (vazio = o cadeado).
    pub icone: &'a str,
    /// Os dois campos que têm de ser iguais (a senha nova e a confirmação).
    pub confirmar: Option<(usize, usize)>,
    /// Um aviso em vermelho ao abrir (a tentativa anterior não deu certo).
    pub erro: Option<&'a str>,
}

/// O que um formulário respondeu.
#[derive(Debug, PartialEq)]
pub enum Valores {
    Esperando,
    Cancelado,
    /// Os valores dos campos, na ordem.
    Prontos(Vec<String>),
}

#[derive(Debug, PartialEq)]
pub enum Resposta {
    /// A janela ainda está aberta.
    Esperando,
    /// Fechada sem a senha (Cancelar, Esc, ou a janela não abriu).
    Cancelado,
    /// A senha, já conferida.
    Senha(String),
}

/// O glove-auth ao lado deste programa (a instalação põe todos juntos); senão, o do PATH.
fn programa() -> std::path::PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("glove-auth"))).filter(|p| p.exists()).unwrap_or_else(|| "glove-auth".into())
}

impl Pedido {
    /// Abre a janela de senha, dizendo o que vai ser feito ("Atualizar o Glove.").
    /// None se o glove-auth não está instalado: quem chama pergunta na própria janela.
    pub fn novo(o_que: &str) -> Option<Self> {
        Self::com(Command::new(programa()).arg("--sudo").env("GLOVE_AUTH_MESSAGE", o_que))
    }

    /// Abre o formulário. None se o glove-auth não está instalado.
    pub fn formulario(f: &Formulario) -> Option<Self> {
        let campos: Vec<String> = f.campos.iter().map(|(l, secret)| if *secret { format!("*{l}") } else { l.to_string() }).collect();
        let mut cmd = Command::new(programa());
        cmd.arg("--fields")
            .env("GLOVE_AUTH_TITLE", f.titulo)
            .env("GLOVE_AUTH_MESSAGE", f.mensagem)
            .env("GLOVE_AUTH_FIELDS", campos.join("\n"))
            .env("GLOVE_AUTH_BUTTON", f.botao)
            .env("GLOVE_AUTH_ICON", f.icone)
            .env("GLOVE_AUTH_ERROR", f.erro.unwrap_or(""));
        if let Some((a, b)) = f.confirmar {
            cmd.env("GLOVE_AUTH_CONFIRM", format!("{a}-{b}"));
        }
        Self::com(&mut cmd)
    }

    /// Como está o formulário, sem esperar (para chamar a cada quadro).
    pub fn valores(&mut self) -> Valores {
        match self.child.try_wait() {
            Ok(None) => Valores::Esperando,
            Ok(Some(status)) if status.success() => {
                let mut out = String::new();
                if let Some(mut o) = self.child.stdout.take() {
                    let _ = o.read_to_string(&mut out);
                }
                Valores::Prontos(out.lines().map(str::to_string).collect())
            }
            _ => Valores::Cancelado,
        }
    }

    fn com(cmd: &mut Command) -> Option<Self> {
        let child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
        Some(Self { child })
    }

    /// Como está o pedido, sem esperar (para chamar a cada quadro).
    pub fn resposta(&mut self) -> Resposta {
        match self.child.try_wait() {
            Ok(None) => Resposta::Esperando,
            Ok(Some(status)) if status.success() => {
                let mut senha = String::new();
                if let Some(mut out) = self.child.stdout.take() {
                    let _ = out.read_to_string(&mut senha);
                }
                let senha = senha.trim_end_matches(['\n', '\r']).to_string();
                if senha.is_empty() { Resposta::Cancelado } else { Resposta::Senha(senha) }
            }
            _ => Resposta::Cancelado,
        }
    }
}

/// What a person gave to run commands as administrator.
pub enum Credential {
    /// The password, already checked: it goes in the input of `sudo -S`.
    Password(String),
    /// A finger: there is no password, and glove-auth (which sudo authorized) runs the commands.
    Finger(Session),
}

/// How a request for a [`Credential`] is.
pub enum Credentialed {
    Waiting,
    Cancelled,
    Ready(Credential),
}

/// What glove-auth says instead of a password when a finger entered (nobody types a \x01).
pub const READY: &str = "\u{1}ready";

/// A request for a [`Credential`]: the same window, which also takes a finger.
pub struct AdminRequest {
    child: Option<Child>,
    first: Receiver<Option<(String, BufReader<ChildStdout>)>>,
}

impl AdminRequest {
    /// Opens the window, saying what is going to be done. None: glove-auth is not installed.
    pub fn new(what: &str) -> Option<Self> {
        Self::with(Command::new(programa()).arg("--sudo").env("GLOVE_AUTH_MESSAGE", what).env("GLOVE_AUTH_SESSION", "1"))
    }

    fn with(cmd: &mut Command) -> Option<Self> {
        let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
        let mut out = BufReader::new(child.stdout.take()?);
        let (tx, first) = channel();
        std::thread::spawn(move || {
            let mut l = String::new();
            let got = out.read_line(&mut l).is_ok_and(|n| n > 0);
            let _ = tx.send(got.then(|| (l.trim_end_matches(['\n', '\r']).to_string(), out)));
        });
        Some(Self { child: Some(child), first })
    }

    /// How it is, without waiting (to call on every frame).
    pub fn poll(&mut self) -> Credentialed {
        match self.first.try_recv() {
            Err(TryRecvError::Empty) => Credentialed::Waiting,
            Ok(Some((l, out))) if l == READY => match self.child.take().and_then(|mut c| Some((c.stdin.take()?, c))) {
                Some((input, child)) => Credentialed::Ready(Credential::Finger(Session { child: Some(child), input: Some(input), out })),
                None => Credentialed::Cancelled,
            },
            // It is only written after being checked; the end of the program is awaited in drop.
            Ok(Some((l, _))) if !l.is_empty() => Credentialed::Ready(Credential::Password(l)),
            _ => Credentialed::Cancelled,
        }
    }
}

impl Drop for AdminRequest {
    /// The app closed (or gave up) with the window open: it closes too.
    fn drop(&mut self) {
        if let Some(c) = &mut self.child {
            if let Ok(None) = c.try_wait() {
                let _ = c.kill();
            }
            let _ = c.wait();
        }
    }
}

/// glove-auth, authorized by a finger, waiting for commands. Each one runs with sudo; when this
/// is dropped it forgets the authorization and ends (a command that is running finishes).
pub struct Session {
    child: Option<Child>,
    input: Option<ChildStdin>,
    out: BufReader<ChildStdout>,
}

/// A line written by a command of a [`Session`].
pub enum Output<'a> {
    Out(&'a str),
    Err(&'a str),
}

impl Session {
    /// Runs a command and waits for it, telling each line. Whether it ended well.
    pub fn run(&mut self, args: &[String], mut tell: impl FnMut(Output)) -> std::io::Result<bool> {
        let input = self.input.as_mut().ok_or(std::io::ErrorKind::BrokenPipe)?;
        // How many, and each one ended by a zero (no argument can have it).
        let mut msg = format!("{}\n", args.len()).into_bytes();
        for a in args {
            msg.extend(a.bytes().filter(|b| *b != 0));
            msg.push(0);
        }
        input.write_all(&msg)?;
        input.flush()?;
        let mut l = Vec::new();
        loop {
            l.clear();
            if self.out.read_until(b'\n', &mut l)? == 0 {
                return Err(std::io::ErrorKind::UnexpectedEof.into());
            }
            let t = String::from_utf8_lossy(&l);
            let t = t.trim_end_matches(['\n', '\r']);
            match t.split_at_checked(1) {
                Some(("o", t)) => tell(Output::Out(t)),
                Some(("e", t)) => tell(Output::Err(t)),
                Some(("x", code)) => return Ok(code == "0"),
                _ => {}
            }
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // Without its input it ends by itself.
        self.input = None;
        if let Some(mut c) = self.child.take() {
            std::thread::spawn(move || c.wait());
        }
    }
}

impl Drop for Pedido {
    /// O app fechou (ou desistiu) com a janela de senha aberta: ela fecha junto.
    fn drop(&mut self) {
        if let Ok(None) = self.child.try_wait() {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn wait(p: &mut AdminRequest) -> Credentialed {
        let t = Instant::now();
        loop {
            match p.poll() {
                Credentialed::Waiting if t.elapsed() < Duration::from_secs(5) => std::thread::sleep(Duration::from_millis(10)),
                r => return r,
            }
        }
    }

    #[test]
    fn a_credential_is_a_password_or_a_session() {
        let mut p = AdminRequest::with(Command::new("sh").args(["-c", "echo 'my password'"])).unwrap();
        assert!(matches!(wait(&mut p), Credentialed::Ready(Credential::Password(s)) if s == "my password"));
        let mut p = AdminRequest::with(Command::new("sh").args(["-c", "exit 1"])).unwrap();
        assert!(matches!(wait(&mut p), Credentialed::Cancelled));
        // A glove-auth that says yes and answers one command.
        let script = r#"printf '\001ready\n'; read n; printf 'oline %s\neproblem\nx0\n' "$n"; read n; echo x3"#;
        let mut p = AdminRequest::with(Command::new("sh").args(["-c", script])).unwrap();
        let Credentialed::Ready(Credential::Finger(mut s)) = wait(&mut p) else { panic!() };
        drop(p);
        let mut said = Vec::new();
        let args = ["a".to_string(), "b c".to_string()];
        let ok = s.run(&args, |o| said.push(match o { Output::Out(l) => format!("out {l}"), Output::Err(l) => format!("err {l}") })).unwrap();
        assert!(ok);
        assert_eq!(said, ["out line 2", "err problem"]);
    }

    fn espera(p: &mut Pedido) -> Resposta {
        let t = Instant::now();
        loop {
            match p.resposta() {
                Resposta::Esperando if t.elapsed() < Duration::from_secs(5) => std::thread::sleep(Duration::from_millis(10)),
                r => return r,
            }
        }
    }

    #[test]
    fn valores_do_formulario() {
        let mut p = Pedido::com(Command::new("sh").args(["-c", "printf 'fabio\\nsegredo\\n'"])).unwrap();
        let t = Instant::now();
        let v = loop {
            match p.valores() {
                Valores::Esperando if t.elapsed() < Duration::from_secs(5) => std::thread::sleep(Duration::from_millis(10)),
                v => break v,
            }
        };
        assert_eq!(v, Valores::Prontos(vec!["fabio".into(), "segredo".into()]));
        let mut p = Pedido::com(Command::new("sh").args(["-c", "exit 1"])).unwrap();
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(p.valores(), Valores::Cancelado);
    }

    #[test]
    fn senha_cancelado_e_fechado() {
        // A janela devolveu a senha (sai com sucesso e a escreve).
        let mut p = Pedido::com(Command::new("sh").args(["-c", "sleep 0.1; echo 'minha senha'"])).unwrap();
        assert_eq!(p.resposta(), Resposta::Esperando);
        assert_eq!(espera(&mut p), Resposta::Senha("minha senha".into()));
        // Cancelar: sai com erro.
        let mut p = Pedido::com(Command::new("sh").args(["-c", "exit 1"])).unwrap();
        assert_eq!(espera(&mut p), Resposta::Cancelado);
        // Saiu com sucesso sem escrever nada: não é senha.
        let mut p = Pedido::com(&mut Command::new("true")).unwrap();
        assert_eq!(espera(&mut p), Resposta::Cancelado);
        // O programa não existe: sem janela.
        assert!(Pedido::com(&mut Command::new("glove-auth-que-nao-existe")).is_none());
        // Largar o pedido fecha a janela que ficou aberta (não espera os 30 s).
        let t = Instant::now();
        drop(Pedido::com(Command::new("sleep").arg("30")).unwrap());
        assert!(t.elapsed() < Duration::from_secs(5));
    }
}
