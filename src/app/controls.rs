pub fn shortcut_line(ui: &mut egui::Ui, parts: &[(&str, bool)], description: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for (label, boxed) in parts {
            if *boxed {
                keycap(ui, label);
            } else {
                ui.label(*label);
            }
        }

        ui.add_space(6.0);
        ui.label(egui::RichText::new(description).size(12.0));
    });
}

fn keycap(ui: &mut egui::Ui, label: &str) {
    egui::Frame::new()
        .fill(egui::Color32::from_rgba_unmultiplied(255, 255, 255, 18))
        .stroke(egui::Stroke::new(
            1.0_f32,
            egui::Color32::from_rgb(180, 205, 185),
        ))
        .corner_radius(2.0)
        .inner_margin(egui::Margin::symmetric(4, 1))
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new(label)
                    .color(egui::Color32::WHITE)
                    .size(12.0)
                    .strong(),
            );
        });
}
