use eframe::egui::{Color32, Pos2, Rect, Shape, Stroke, Ui, Vec2, pos2, vec2};

#[derive(Debug, Clone, Copy)]
pub enum IconKind {
    FolderOpen,
    Folder,
    File,
    Tex,
    Bib,
    Pdf,
    FilePlus,
    Play,
    Sliders,
    Panel,
    Monitor,
    Sun,
    Moon,
    Save,
    Branch,
    Refresh,
    ArrowRight,
    ChevronLeft,
    ChevronRight,
    Plus,
    Minus,
    Download,
    Terminal,
    Close,
}

/// Draw crisp vector icons directly onto the GPU painter — zero SVG parser, zero texture overhead.
pub fn paint_icon(ui: &Ui, rect: Rect, kind: IconKind, color: Color32) {
    let p = ui.painter();
    let s = rect.width().min(rect.height()) / 24.0;
    let origin = rect.center() - vec2(12.0 * s, 12.0 * s);
    let pt = |x: f32, y: f32| -> Pos2 { pos2(origin.x + x * s, origin.y + y * s) };
    let stroke = Stroke::new((1.65 * s).max(1.2), color);

    let poly = |pts: &[(f32, f32)], closed: bool| {
        let mapped: Vec<Pos2> = pts.iter().map(|&(x, y)| pt(x, y)).collect();
        if closed {
            p.add(Shape::closed_line(mapped, stroke));
        } else {
            p.add(Shape::line(mapped, stroke));
        }
    };

    match kind {
        IconKind::Play => {
            p.add(Shape::convex_polygon(
                vec![pt(8.0, 5.0), pt(19.0, 12.0), pt(8.0, 19.0)],
                color,
                Stroke::NONE,
            ));
        }
        IconKind::Folder | IconKind::FolderOpen => {
            poly(&[(3.0, 5.0), (9.0, 5.0), (12.0, 8.0), (21.0, 8.0), (21.0, 19.0), (3.0, 19.0)], true);
        }
        IconKind::File => {
            poly(&[(6.0, 3.0), (14.0, 3.0), (18.0, 7.0), (18.0, 21.0), (6.0, 21.0)], true);
            poly(&[(9.0, 12.0), (15.0, 12.0)], false);
            poly(&[(9.0, 16.0), (15.0, 16.0)], false);
        }
        IconKind::Tex => {
            poly(&[(6.0, 3.0), (14.0, 3.0), (18.0, 7.0), (18.0, 21.0), (6.0, 21.0)], true);
            poly(&[(9.0, 12.0), (15.0, 12.0)], false);
            poly(&[(12.0, 12.0), (12.0, 17.0)], false);
        }
        IconKind::Bib => {
            poly(&[(6.0, 3.0), (14.0, 3.0), (18.0, 7.0), (18.0, 21.0), (6.0, 21.0)], true);
            p.rect_stroke(Rect::from_min_max(pt(10.0, 12.0), pt(14.0, 17.0)), 0.0, stroke, eframe::egui::StrokeKind::Middle);
        }
        IconKind::Pdf => {
            poly(&[(6.0, 3.0), (14.0, 3.0), (18.0, 7.0), (18.0, 21.0), (6.0, 21.0)], true);
            poly(&[(9.0, 13.0), (15.0, 13.0)], false);
            poly(&[(9.0, 16.0), (13.0, 16.0)], false);
        }
        IconKind::FilePlus => {
            poly(&[(6.0, 3.0), (14.0, 3.0), (18.0, 7.0), (18.0, 21.0), (6.0, 21.0)], true);
            poly(&[(9.0, 14.0), (15.0, 14.0)], false);
            poly(&[(12.0, 11.0), (12.0, 17.0)], false);
        }
        IconKind::Sliders => {
            poly(&[(4.0, 7.0), (20.0, 7.0)], false);
            poly(&[(4.0, 17.0), (20.0, 17.0)], false);
            p.circle_filled(pt(9.0, 7.0), 2.5 * s, color);
            p.circle_filled(pt(15.0, 17.0), 2.5 * s, color);
        }
        IconKind::Panel => {
            p.rect_stroke(Rect::from_min_max(pt(3.0, 4.0), pt(21.0, 20.0)), 2.0 * s, stroke, eframe::egui::StrokeKind::Middle);
            poly(&[(9.0, 4.0), (9.0, 20.0)], false);
        }
        IconKind::Monitor => {
            p.rect_stroke(Rect::from_min_max(pt(3.0, 4.0), pt(21.0, 17.0)), 2.0 * s, stroke, eframe::egui::StrokeKind::Middle);
            poly(&[(8.0, 21.0), (16.0, 21.0)], false);
            poly(&[(12.0, 17.0), (12.0, 21.0)], false);
        }
        IconKind::Sun => {
            p.circle_stroke(pt(12.0, 12.0), 4.0 * s, stroke);
            for (x1, y1, x2, y2) in [
                (12.0, 2.0, 12.0, 4.0), (12.0, 20.0, 12.0, 22.0),
                (2.0, 12.0, 4.0, 12.0), (20.0, 12.0, 22.0, 12.0),
                (5.0, 5.0, 6.5, 6.5), (17.5, 17.5, 19.0, 19.0),
                (5.0, 19.0, 6.5, 17.5), (17.5, 6.5, 19.0, 5.0),
            ] {
                poly(&[(x1, y1), (x2, y2)], false);
            }
        }
        IconKind::Moon => {
            p.circle_stroke(pt(12.0, 12.0), 7.5 * s, stroke);
        }
        IconKind::Save => {
            poly(&[(4.0, 3.0), (16.0, 3.0), (20.0, 7.0), (20.0, 21.0), (4.0, 21.0)], true);
            p.rect_stroke(Rect::from_min_max(pt(8.0, 3.0), pt(16.0, 9.0)), 0.0, stroke, eframe::egui::StrokeKind::Middle);
            p.rect_stroke(Rect::from_min_max(pt(8.0, 13.0), pt(16.0, 21.0)), 0.0, stroke, eframe::egui::StrokeKind::Middle);
        }
        IconKind::Branch => {
            p.circle_stroke(pt(6.0, 5.0), 2.2 * s, stroke);
            p.circle_stroke(pt(6.0, 19.0), 2.2 * s, stroke);
            p.circle_stroke(pt(18.0, 6.0), 2.2 * s, stroke);
            poly(&[(6.0, 7.2), (6.0, 16.8)], false);
            poly(&[(6.0, 15.0), (12.0, 12.0), (18.0, 8.2)], false);
        }
        IconKind::Refresh => {
            p.circle_stroke(pt(12.0, 12.0), 7.0 * s, stroke);
            poly(&[(16.0, 5.0), (19.0, 8.0), (15.0, 9.0)], false);
        }
        IconKind::ArrowRight => {
            poly(&[(4.0, 12.0), (19.0, 12.0)], false);
            poly(&[(13.0, 6.0), (19.0, 12.0), (13.0, 18.0)], false);
        }
        IconKind::ChevronLeft => {
            poly(&[(15.0, 6.0), (9.0, 12.0), (15.0, 18.0)], false);
        }
        IconKind::ChevronRight => {
            poly(&[(9.0, 6.0), (15.0, 12.0), (9.0, 18.0)], false);
        }
        IconKind::Plus => {
            poly(&[(12.0, 5.0), (12.0, 19.0)], false);
            poly(&[(5.0, 12.0), (19.0, 12.0)], false);
        }
        IconKind::Minus => {
            poly(&[(5.0, 12.0), (19.0, 12.0)], false);
        }
        IconKind::Download => {
            poly(&[(12.0, 3.0), (12.0, 15.0)], false);
            poly(&[(8.0, 11.0), (12.0, 15.0), (16.0, 11.0)], false);
            poly(&[(4.0, 17.0), (4.0, 21.0), (20.0, 21.0), (20.0, 17.0)], false);
        }
        IconKind::Terminal => {
            poly(&[(4.0, 6.0), (10.0, 12.0), (4.0, 18.0)], false);
            poly(&[(13.0, 18.0), (20.0, 18.0)], false);
        }
        IconKind::Close => {
            poly(&[(6.0, 6.0), (18.0, 18.0)], false);
            poly(&[(18.0, 6.0), (6.0, 18.0)], false);
        }
    }
}

pub fn icon_button(ui: &mut Ui, kind: IconKind, tooltip: &str, size: f32, color: Color32) -> eframe::egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), eframe::egui::Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, 5.0, ui.visuals().widgets.hovered.bg_fill);
    }
    paint_icon(ui, rect.shrink(size * 0.22), kind, color);
    response.on_hover_text(tooltip)
}
