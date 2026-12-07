use super::*;

/// 以超长中英文大纲和最近文件驱动生产侧栏的真实缩放，边界必须始终与正文相接。
#[test]
fn shrinking_sidebar_never_allocates_an_unpainted_band() {
    let ctx = egui::Context::default();
    platform::configure_fonts(&ctx);
    ctx.set_theme(egui::Theme::Light);
    let heading = "DeepSeek Super-agent 与 Weight-Space Programming 技术成果与后续研究方向";
    let source = format!(
        "# {heading}\n\n## {}\n\n###### 深层标题用于检查缩进在窄侧栏中也不会撑宽布局\n\n正文。",
        heading.repeat(3)
    );
    let mut reader = editing_tests::reader(Document::parse(None, source));
    reader.settings.recent = vec![PathBuf::from(format!("C:/qa/{}.md", heading.repeat(4)))];
    let mut boundary = 240.0;
    let mut content_right = 0.0;
    for frame in 0..11 {
        let target = match frame {
            3 => 160.0,
            4 => 100.0,
            5 => 90.0,
            6.. => 180.0,
            _ => boundary,
        };
        let point = egui::pos2(target, 600.0);
        let events = match frame {
            2 | 8 => vec![
                egui::Event::PointerMoved(point),
                egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed: frame == 2,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            3..=7 => vec![egui::Event::PointerMoved(point)],
            _ => Vec::new(),
        };
        let mut allocated_left = 0.0;
        let output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1380.0, 800.0),
                )),
                time: Some(frame as f64 * 0.1),
                events,
                ..Default::default()
            },
            |ui| {
                reader.sidebar(ui);
                allocated_left = ui.available_rect_before_wrap().left();
                egui::CentralPanel::default().show(ui, |ui| {
                    ui.label("正文验证区域");
                });
            },
        );
        let clipped_right = output
            .shapes
            .iter()
            .filter_map(|shape| {
                if let egui::Shape::Text(text) = &shape.shape {
                    if text.galley.job.text.contains("DeepSeek") {
                        return Some(shape.clip_rect.right());
                    }
                }
                None
            })
            .reduce(f32::max)
            .expect("long sidebar entries must actually be rendered");
        output.drop_without_applying_deltas();
        if frame == 1 {
            boundary = allocated_left;
        }
        assert!(
            (allocated_left - clipped_right).abs() <= 1.1,
            "frame {frame}: allocated={allocated_left}, painted={clipped_right}"
        );
        if (3..=7).contains(&frame) {
            assert!(
                (allocated_left - target.clamp(100.0, 520.0)).abs() <= 1.1,
                "sidebar must follow pointer: frame {frame}, width={allocated_left}"
            );
        }
        content_right = allocated_left;
    }
    assert!(
        (content_right - 180.0).abs() <= 1.1,
        "released width must persist"
    );
}
