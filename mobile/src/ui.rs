fn mobile_export_label() -> &'static str {
    if i18n::current() == Lang::PortugueseBr {
        "Exportar…"
    } else {
        "Export…"
    }
}
impl App {
    fn check_android_updates(&mut self, manual: bool) {
        let pt = i18n::current() == Lang::PortugueseBr;
        let request = serde_json::json!(["updates", manual, self.prefs.auto_update, pt]);
        if let Err(error) = crate::bridge(request, None) {
            if manual { self.notify(error, true); }
        }
    }
    fn export_dialog(&mut self, ctx: &egui::Context) {
        use crate::output::Format;
        let pt = i18n::current() == Lang::PortugueseBr;
        let mut open = true;
        let mut save = false;
        egui::Window::new(mobile_export_label())
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0., 0.])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for f in [Format::Pdf, Format::Png, Format::Jpeg] {
                        ui.selectable_value(&mut self.export_format, f, f.label());
                    }
                });
                ui.label(match (self.export_format, pt) {
                    (Format::Pdf, true) => "Um PDF com todas as folhas selecionadas",
                    (Format::Pdf, false) => "One PDF with all selected sheets",
                    (_, true) => "Uma imagem por lado na pasta escolhida",
                    (_, false) => "One image per side in the selected folder",
                });
                ui.horizontal(|ui| {
                    ui.label("DPI");
                    ui.add(egui::DragValue::new(&mut self.s.export_dpi).range(36..=1200));
                });
                save = ui
                    .add_sized(
                        [250., 40.],
                        egui::Button::new(if pt {
                            "Escolher destino…"
                        } else {
                            "Choose destination…"
                        })
                        .fill(ACCENT),
                    )
                    .clicked();
            });
        self.export_open = open && !save;
        if save {
            let name = self.file_name();
            let stem = std::path::Path::new(&name)
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy();
            if let Err(e) = crate::bridge(
                serde_json::json!([
                    "destination",
                    self.export_format.label(),
                    format!("{stem}-print.pdf")
                ]),
                None,
            ) {
                self.notify(e, true)
            }
        }
    }
    fn mobile_events(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        use serde_json::json;
        let Ok(event) = crate::bridge(json!(["poll"]), None) else {
            return;
        };
        let Some(mode) = event[0].as_i64() else {
            return;
        };
        if mode == 7 {
            self.insets = serde_json::from_value(event[1].clone()).unwrap_or_default();
            return;
        }
        if mode == 6 {
            if let Some(id) = self.editing.take() {
                ctx.memory_mut(|m| m.request_focus(id));
                if let Some(t) = event[1].as_str() {
                    input.events.push(egui::Event::Paste(t.into()));
                }
            }
            return;
        }
        if mode == 0 {
            self.notify(event[1].as_str().unwrap_or_default(), true);
            return;
        }
        let paths: Vec<PathBuf> = serde_json::from_value(event[1].clone()).unwrap_or_default();
        let Some(first) = paths.first() else { return };
        match mode {
            3 => self.s.watermark.image = first.display().to_string(),
            4 => {
                self.more.extend(paths);
                if let Some(p) = self.path.clone() {
                    self.load(p);
                }
            }
            5 => self.start_job(Some(first.clone())),
            _ => {
                self.panel = 0;
                self.open_many(paths);
            }
        }
    }
    fn mobile_ui(&mut self, ctx: &egui::Context) {
        let width = ctx.screen_rect().width() * ctx.zoom_factor();
        let z = (width / 460.).clamp(0.65, 1.);
        if (ctx.zoom_factor() - z).abs() > 0.01 {
            ctx.set_zoom_factor(z)
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
        let loaded = !self.sizes_mm.is_empty();
        egui::TopBottomPanel::top("mobile").show(ctx, |ui| {
            ui.add_space(5.);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Print Studio").strong().size(19.));
                if ui.button(tr("Open")).clicked() {
                    crate::pick(1)
                }
                if ui.button("⚙").clicked() {
                    self.prefs_open = true
                }
                if ui.button("?").clicked() {
                    self.manual.open = true
                }
                if let Some(id) = ctx.memory(|m| m.focused()) {
                    self.editing = Some(id);
                }
                if self.editing.is_some() && ui.button("ABC").clicked() {
                    let _ =
                        crate::bridge(serde_json::json!(["keyboard", self.need_password]), None);
                }
            });
            if loaded {
                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(&mut self.panel, 0, tr("🖨  Print preview"));
                    ui.selectable_value(&mut self.panel, 1, tr("Pages"));
                    ui.selectable_value(&mut self.panel, 2, tr("Settings"));
                    if ui
                        .add_enabled(
                            self.job.is_none() && !self.sheets.is_empty(),
                            egui::Button::new(mobile_export_label()),
                        )
                        .clicked()
                    {
                        self.export_open = true;
                    }
                    if ui
                        .add_enabled(
                            self.job.is_none(),
                            egui::Button::new(RichText::new(tr("🖨  Print")).color(Color32::WHITE))
                                .fill(ACCENT),
                        )
                        .clicked()
                    {
                        self.start_job(None)
                    }
                });
            }
            ui.add_space(4.);
        });
        if self.export_open {
            self.export_dialog(ctx);
        }
        egui::TopBottomPanel::bottom("mobile_status").show(ctx, |ui| {
            let now = ui.input(|i| i.time);
            if let Some((msg, bad, t)) = &mut self.toast {
                if *t == 0. {
                    *t = now;
                }
                ui.colored_label(if *bad { pal().err } else { pal().ok }, msg.as_str());
                if now - *t > 7. {
                    self.toast = None;
                }
            } else if loaded {
                ui.label(format!(
                    "{}  ·  {:.0} × {:.0} mm",
                    self.file_name(),
                    self.sheet_mm.0,
                    self.sheet_mm.1
                ));
            }
        });
        match (loaded, self.panel) {
            (true, 1) => {
                self.ui_thumbs(ctx);
                self.ui_central(ctx);
            }
            (true, 2) => self.ui_settings(ctx),
            _ => self.ui_central(ctx),
        }
    }
    fn ui_empty(&mut self, ui: &mut Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height().min(700.) * 0.18);
                ui.add(egui::Image::new(&self.logo).fit_to_exact_size(vec2(96., 96.)));
                ui.heading("Print Studio");
                ui.label("PDF   ·   EPUB   ·   CBZ   ·   JPEG   ·   PNG");
                ui.add_space(20.);
                if self.loading {
                    ui.spinner();
                    ui.label(tr("Opening document…"));
                    return;
                }
                if ui
                    .add_sized(
                        [235., 48.],
                        egui::Button::new(
                            RichText::new(tr("📂  Open file…"))
                                .color(Color32::WHITE)
                                .size(18.),
                        )
                        .fill(ACCENT),
                    )
                    .clicked()
                {
                    crate::pick(1)
                }
                if ui
                    .add_sized([235., 44.], egui::Button::new(tr("🗀  Open folder…")))
                    .clicked()
                {
                    crate::pick(2)
                }
                if let Some(e) = &self.open_error {
                    ui.colored_label(pal().err, e);
                }
            })
        });
    }
}
