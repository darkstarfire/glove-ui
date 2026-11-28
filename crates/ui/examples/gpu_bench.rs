//! Audit (PLANO, Fase 27.5): a tile of text painted on the CPU vs recorded and painted by
//! the real GPU, off screen. `cargo run --release --example gpu_bench`
use glove_ui::paint::draw::{rgba, rrect, solid, Canvas};
use glove_ui::paint::Fonts;

fn tile(c: &mut Canvas, f: &Fonts, rows: bool) {
    c.fill_rect(0.0, 0.0, 800.0, 256.0, &solid(rgba(255, 255, 255, 255)));
    for i in 0..16 {
        let y = i as f32 * 16.0;
        if rows {
            if i % 2 == 1 {
                c.fill_rect(0.0, y, 800.0, 16.0, &solid(rgba(237, 243, 254, 255)));
            }
            c.fill(rrect(4.0, y + 2.0, 12.0, 12.0, 2.0), &solid(rgba(120, 140, 170, 255)));
            f.draw(c, &format!("arquivo-{i}.txt"), 22.0, y + 12.0, 12.0, false, rgba(0, 0, 0, 255));
            f.draw(c, "Hoje, 12:47", 300.0, y + 12.0, 12.0, false, rgba(0, 0, 0, 255));
            f.draw(c, "2 bytes", 480.0, y + 12.0, 12.0, false, rgba(0, 0, 0, 255));
            f.draw(c, "Documento de texto", 560.0, y + 12.0, 12.0, false, rgba(0, 0, 0, 255));
        } else {
            f.draw(c, "o glove desenha cada quadro da tela com cuidado e rapidez para ficar leve quadro tela cuidado leve glove", 10.0, y + 12.0, 12.0, false, rgba(0, 0, 0, 255));
        }
    }
}

fn main() {
    let f = Fonts::load_system().expect("fonts");
    if let Some((send, total, _)) = glove_ui::gpu::bench(800, 256, &[], 200) {
        println!("empty tile: send {send:?} (done {total:?}); GPU: {}", glove_ui::gpu::renderer());
    }
    for (name, rows) in [("editor", false), ("files", true)] {
        for scale in [1.0f32, 1.25, 2.0] {
            let mut c = Canvas::new(800.0, 256.0 / scale, scale).unwrap();
            tile(&mut c, &f, rows);
            let n = 100;
            let t = std::time::Instant::now();
            for _ in 0..n {
                tile(&mut c, &f, rows);
            }
            let cpu = t.elapsed() / n;
            let t = std::time::Instant::now();
            let mut cmds = Vec::new();
            for _ in 0..n {
                c.start_gpu();
                tile(&mut c, &f, rows);
                cmds = c.take_gpu();
            }
            let rec = t.elapsed() / n;
            let (w, h) = (c.px_width() as i32, c.px_height() as i32);
            match glove_ui::gpu::bench(w, h, &cmds, n) {
                Some((send, total, worst)) => println!("{name} ×{scale}: CPU paint {cpu:?} | GPU: record {rec:?} + send {send:?} (done on the GPU {total:?}), {} commands, differs by {worst}", cmds.len()),
                None => println!("{name} ×{scale}: CPU paint {cpu:?} | record {rec:?}; no GPU (EGL surfaceless)"),
            }
        }
    }
}
