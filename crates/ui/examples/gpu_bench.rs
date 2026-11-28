//! Audit (PLANO, Fase 27.5): a tile of text painted on the CPU vs recorded and painted by
//! the real GPU, off screen. `cargo run --release --example gpu_bench`
use glove_ui::paint::draw::{rgba, rrect, solid, vgrad, Canvas};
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

/// A whole window like the Files: toolbar, side bar, list.
fn window(c: &mut Canvas, f: &Fonts) {
    c.clear(rgba(236, 236, 236, 255));
    c.fill_rect(0.0, 0.0, 1280.0, 60.0, &vgrad(0.0, 60.0, &[(0.0, rgba(232, 232, 232, 255)), (1.0, rgba(200, 200, 200, 255))]));
    c.fill_rect(0.0, 60.0, 200.0, 740.0, &solid(rgba(222, 228, 236, 255)));
    for (i, t) in ["Disco", "Rede", "fabio", "Aplicativos", "Documentos", "Imagens"].iter().enumerate() {
        f.draw(c, t, 30.0, 90.0 + i as f32 * 24.0, 12.0, false, rgba(0, 0, 0, 255));
    }
    for i in 0..44 {
        let y = 70.0 + i as f32 * 16.0;
        if i % 2 == 1 {
            c.fill_rect(200.0, y, 1080.0, 16.0, &solid(rgba(237, 243, 254, 255)));
        }
        c.fill(rrect(204.0, y + 2.0, 12.0, 12.0, 2.0), &solid(rgba(120, 140, 170, 255)));
        f.draw(c, &format!("arquivo-{i}.txt"), 222.0, y + 12.0, 12.0, false, rgba(0, 0, 0, 255));
        f.draw(c, "Hoje, 12:47", 600.0, y + 12.0, 12.0, false, rgba(0, 0, 0, 255));
        f.draw(c, "2 bytes", 800.0, y + 12.0, 12.0, false, rgba(0, 0, 0, 255));
        f.draw(c, "Documento de texto", 900.0, y + 12.0, 12.0, false, rgba(0, 0, 0, 255));
    }
}

fn main() {
    let f0 = Fonts::load_system().expect("fonts");
    for scale in [1.0f32, 1.25] {
        let mut c = Canvas::new(1280.0 / scale, 800.0 / scale, scale).unwrap();
        let n = 30;
        let paint = |c: &mut Canvas| window(c, &f0);
        paint(&mut c);
        let t = std::time::Instant::now();
        let mut dst = vec![0u8; c.data().len()];
        for _ in 0..n {
            paint(&mut c);
            // What sending by wl_shm adds: RGBA -> BGRA into the buffer.
            for (d, s) in dst.chunks_exact_mut(4).zip(c.data().chunks_exact(4)) {
                d[0] = s[2];
                d[1] = s[1];
                d[2] = s[0];
                d[3] = s[3];
            }
        }
        let cpu = t.elapsed() / n;
        let t = std::time::Instant::now();
        let mut cmds = Vec::new();
        c.start_gpu();
        c.take_gpu();
        for _ in 0..n {
            // A window painted only by the GPU stays clear between frames.
            c.start_gpu_clean();
            paint(&mut c);
            cmds = c.take_gpu();
        }
        let rec = t.elapsed() / n;
        let (w, h) = (c.px_width() as i32, c.px_height() as i32);
        if let Some((send, total, worst)) = glove_ui::gpu::bench(w, h, &cmds, n) {
            println!("window ×{scale}: CPU paint + wl_shm {cpu:?} | GPU: record {rec:?} + send {send:?} (done on the GPU {total:?}), {} commands, differs by {worst}", cmds.len());
        }
    }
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
