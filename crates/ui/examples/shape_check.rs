//! The pieces full of shapes (rounded rectangles, circles, gradients) drawn by the GPU
//! (`GCmd::Shape`) against the same list played on the CPU: the worst difference of a
//! channel and how many pixels differ by more than 24. Run with a GPU emulated on the CPU
//! to test without the real one: `LIBGL_ALWAYS_SOFTWARE=1 GLOVE_GPU_PAINT_SOFTWARE=1`.
use glove_ui::paint::chrome::{self, set_chrome_gpu, MenuItem};
use glove_ui::paint::draw::Canvas;
use glove_ui::paint::gpu::GCmd;
use glove_ui::paint::{widgets, Fonts};

fn main() {
    let f = Fonts::load_system().expect("fonts");
    for variant in ["light", "modern", "modern-dark", "graphite"] {
        let theme = glove_ui::paint::Theme::new(glove_ui::paint::theme::Variant::from_config(variant));
        for scale in [1.0f32, 1.25, 2.0] {
            let items = vec![MenuItem::item("Abrir"), MenuItem::item("Duplicar"), MenuItem::item("Mover para o Lixo")];
            let pieces: Vec<(&str, Box<dyn Fn() -> Option<Canvas>>)> = vec![
                ("menu", Box::new(|| chrome::menu(&f, &theme, &items, Some(1), scale))),
                ("force_quit", Box::new(|| chrome::force_quit_panel(&f, &theme, &[], None, None, None, false, scale))),
                ("calculator", Box::new(|| widgets::calculator(&f, "1234", Some("7"), true, scale))),
                ("calendar", Box::new(|| widgets::calendar(&f, (2026, 12, 11), (2026, 12), scale))),
                ("clock_face", Box::new(|| widgets::clock_face(&f, "Sao Paulo", scale))),
                ("osd", Box::new(|| chrome::osd(chrome::OsdKind::Volume, 0.6, false, 1.0, scale))),
                ("dock_label", Box::new(|| chrome::dock_label(&f, "Arquivos", scale))),
                ("wall_waves", Box::new(|| glove_ui::paint::wallpaper::render_part_gpu(&theme, "waves", 400.0, 250.0, scale))),
                ("wall_aurora", Box::new(|| glove_ui::paint::wallpaper::render_part_gpu(&theme, "aurora", 400.0, 250.0, scale))),
                ("clipped", Box::new(|| {
                    // A gradient box cut to a rounded one, a ring cut to an oval, a fading
                    // picture and a picture painted elsewhere (the cases moved to the GPU).
                    let mut c = chrome::gpu_canvas(300.0, 160.0, scale)?;
                    let g = glove_ui::paint::draw::vgrad(10.0, 90.0, &[(0.0, glove_ui::paint::Color::from_rgba8(40, 90, 200, 255)), (1.0, glove_ui::paint::Color::from_rgba8(240, 240, 250, 255))]);
                    c.fill_clipped(glove_ui::paint::draw::rrect(0.0, 0.0, 140.0, 60.0, 4.0), &g, glove_ui::paint::draw::rrect(10.0, 10.0, 120.0, 80.0, 18.0));
                    let mut solid = glove_ui::paint::tiny_skia::Paint::default();
                    solid.anti_alias = true;
                    solid.set_color_rgba8(200, 60, 40, 200);
                    c.fill_clipped(glove_ui::paint::draw::rrect(150.0, 20.0, 130.0, 50.0, 25.0), &solid, glove_ui::paint::draw::oval(160.0, 0.0, 120.0, 120.0));
                    let mut pic = glove_ui::paint::Pixmap::new((40.0 * scale) as u32, (30.0 * scale) as u32)?;
                    pic.fill(glove_ui::paint::Color::from_rgba8(30, 160, 90, 255));
                    let pp = glove_ui::paint::tiny_skia::PixmapPaint { opacity: 0.5, quality: glove_ui::paint::tiny_skia::FilterQuality::Bilinear, ..Default::default() };
                    c.draw_pixmap_t(pic.as_ref(), &pp, glove_ui::paint::tiny_skia::Transform::from_translate(20.0 * scale, 110.0 * scale));
                    let mut other = Canvas::new(50.0, 30.0, scale)?;
                    other.clear(glove_ui::paint::Color::from_rgba8(90, 30, 160, 255));
                    c.draw_canvas(&other, 120.0, 110.0);
                    Some(c)
                })),
                ("shadow", Box::new(|| {
                    let spec = glove_ui::paint::draw::ShadowSpec { blur: 20.0, offset_y: 5.0, radius: 6.0, alpha: 0.5 };
                    let mut c = chrome::gpu_canvas(340.0, 260.0, scale)?;
                    let sh = Canvas::shadow_gpu(-24.0, -24.0, 340.0, 260.0, 292.0, 200.0, &spec, scale)?;
                    c.draw_canvas(&sh, 0.0, 0.0);
                    Some(c)
                })),
                ("free", Box::new(|| {
                    // Free shapes (`ShapeCmd::segs`): a star, a wave with curves, a curved
                    // outline, a ring by the even-odd rule, a wavy underline.
                    use glove_ui::paint::tiny_skia::{FillRule, PathBuilder};
                    let mut c = chrome::gpu_canvas(360.0, 200.0, scale)?;
                    let mut paint = glove_ui::paint::tiny_skia::Paint::default();
                    paint.anti_alias = true;
                    paint.set_color_rgba8(30, 90, 200, 230);
                    let mut pb = PathBuilder::new();
                    for i in 0..10 {
                        let a = i as f32 * std::f32::consts::PI / 5.0 - std::f32::consts::FRAC_PI_2;
                        let r = if i % 2 == 0 { 45.0 } else { 18.0 };
                        let (x, y) = (60.0 + r * a.cos(), 60.0 + r * a.sin());
                        if i == 0 { pb.move_to(x, y) } else { pb.line_to(x, y) }
                    }
                    pb.close();
                    c.fill(pb.finish(), &paint);
                    let mut pb = PathBuilder::new();
                    pb.move_to(120.0, 100.0);
                    pb.cubic_to(150.0, 20.0, 190.0, 160.0, 230.0, 40.0);
                    pb.quad_to(250.0, 90.0, 230.0, 110.0);
                    pb.close();
                    let g = glove_ui::paint::draw::vgrad(30.0, 110.0, &[(0.0, glove_ui::paint::Color::from_rgba8(240, 120, 40, 255)), (1.0, glove_ui::paint::Color::from_rgba8(160, 30, 120, 255))]);
                    c.fill(pb.finish(), &g);
                    let mut pb = PathBuilder::new();
                    pb.move_to(250.0, 20.0);
                    pb.cubic_to(340.0, 20.0, 260.0, 110.0, 345.0, 110.0);
                    paint.set_color_rgba8(20, 20, 20, 255);
                    c.stroke(pb.finish(), &paint, 3.0);
                    let mut pb = PathBuilder::new();
                    pb.push_circle(60.0, 150.0, 35.0);
                    pb.push_circle(60.0, 150.0, 20.0);
                    paint.set_color_rgba8(40, 160, 90, 255);
                    c.fill_rule(pb.finish(), &paint, FillRule::EvenOdd);
                    let mut pb = PathBuilder::new();
                    pb.move_to(120.0, 170.0);
                    let mut x = 120.0;
                    let mut up = true;
                    while x < 340.0 {
                        pb.quad_to(x + 2.0, if up { 167.0 } else { 173.0 }, x + 4.0, 170.0);
                        x += 4.0;
                        up = !up;
                    }
                    paint.set_color_rgba8(220, 40, 40, 255);
                    c.stroke(pb.finish(), &paint, 1.0);
                    Some(c)
                })),
                ("saver_waves", Box::new(|| {
                    let mut c = chrome::gpu_canvas(400.0, 250.0, scale)?;
                    glove_ui::paint::saver::draw(&mut c, &f, "waves", 400.0, 250.0, 7.5, ("10:42", "sexta"));
                    Some(c)
                })),
            ];
            let only = std::env::var("GLOVE_SHAPE_ONLY").ok();
            for (name, make) in &pieces {
                if only.as_deref().is_some_and(|o| o != format!("{variant}/{scale}/{name}")) {
                    continue;
                }
                set_chrome_gpu(true);
                let Some(mut c) = make() else { continue };
                set_chrome_gpu(false);
                let cmds = c.take_gpu();
                let shapes = cmds.iter().filter(|c| matches!(c, GCmd::Shape(_))).count();
                let (w, h) = (c.px_width() as i32, c.px_height() as i32);
                match glove_ui::gpu::bench_diff(w, h, &cmds) {
                    Some((worst, many)) => println!("{variant:12} ×{scale:<4} {name:12} shapes {shapes:3}  worst {worst:3}  pixels >24: {many}"),
                    None => println!("{variant:12} ×{scale:<4} {name:12}: no GPU"),
                }
            }
        }
    }
}
