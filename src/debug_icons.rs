pub fn clipboard_button(ui: &mut egui::Ui) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(24.0, 20.0), egui::Sense::click());
    let stroke = egui::Stroke::new(1.2_f32, ui.visuals().text_color());

    if response.hovered() {
        ui.painter().rect_filled(
            rect.shrink(1.0),
            3.0,
            egui::Color32::from_rgba_unmultiplied(210, 235, 215, 45),
        );
    }
    ui.painter().rect_stroke(
        egui::Rect::from_min_size(rect.min + egui::vec2(7.0, 3.0), egui::vec2(10.0, 12.0)),
        1.0,
        stroke,
        egui::StrokeKind::Outside,
    );
    ui.painter().rect_stroke(
        egui::Rect::from_min_size(rect.min + egui::vec2(4.0, 6.0), egui::vec2(10.0, 12.0)),
        1.0,
        stroke,
        egui::StrokeKind::Outside,
    );

    response.on_hover_text("Copy runtime debug to clipboard [C]")
}

pub fn screenshot_button(ui: &mut egui::Ui) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(24.0, 20.0), egui::Sense::click());
    let stroke = egui::Stroke::new(1.2_f32, ui.visuals().text_color());
    let body = egui::Rect::from_min_size(rect.min + egui::vec2(3.0, 6.0), egui::vec2(18.0, 11.0));

    if response.hovered() {
        ui.painter().rect_filled(
            rect.shrink(1.0),
            3.0,
            egui::Color32::from_rgba_unmultiplied(210, 235, 215, 45),
        );
    }
    ui.painter()
        .rect_stroke(body, 2.0, stroke, egui::StrokeKind::Outside);
    ui.painter().line_segment(
        [
            rect.min + egui::vec2(7.0, 6.0),
            rect.min + egui::vec2(9.0, 3.0),
        ],
        stroke,
    );
    ui.painter().line_segment(
        [
            rect.min + egui::vec2(9.0, 3.0),
            rect.min + egui::vec2(14.0, 3.0),
        ],
        stroke,
    );
    ui.painter()
        .circle_stroke(rect.min + egui::vec2(12.0, 11.5), 3.0, stroke);

    response.on_hover_text("Save screenshot to artifacts/")
}
