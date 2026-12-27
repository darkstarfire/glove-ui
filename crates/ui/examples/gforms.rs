//! Glove Forms: abre uma tela `.gform` e mostra os eventos dela.
//!
//!     cargo run --release -p glove-ui --example gforms -- crates/ui/examples/forms/cadastro.gform

use glove_ui::form::Form;
use glove_ui::{run, App, Ui, WindowOptions};

struct Tela {
    form: Form,
}

impl App for Tela {
    fn ui(&mut self, ui: &mut Ui) {
        self.form.show(ui);
        for (id, kind) in self.form.events() {
            println!("{id}: {kind:?}");
        }
        // O exemplo de cadastro: o código fala com a tela pelos ids.
        if self.form.clicked("salvar") {
            let msg = if self.form.text("nome").trim().is_empty() { "Falta o nome.".to_string() } else { format!("Salvo: {}", self.form.text("nome")) };
            self.form.set_text("estado", &msg);
        }
        if self.form.clicked("limpar") {
            for id in ["nome", "email", "senha"] {
                self.form.set_text(id, "");
            }
            self.form.set_text("estado", "");
        }
        if self.form.changed("avisos") {
            let on = self.form.checked("avisos");
            self.form.set("frequencia", "ativo", if on { "sim" } else { "nao" });
        }
    }
}

fn main() {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("uso: gforms <tela.gform>");
        std::process::exit(2);
    };
    let form = match Form::load(&path) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("{path}:{e}");
            std::process::exit(1);
        }
    };
    let opts = WindowOptions { title: form.title().to_string(), app_id: "glove.Forms".into(), size: (440, 470), fixed: false, min_size: None };
    if let Err(e) = run(opts, Tela { form }) {
        eprintln!("{e}");
    }
}
