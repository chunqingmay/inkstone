use eframe::egui::{
    self,
    text::{CCursor, CCursorRange},
};
use std::{ops::Range, sync::Arc};

/// 在无键盘焦点时绘制保留选区，使用原生选区配色和逐行文字几何，保证换行后仍准确。
pub fn highlight(
    ui: &egui::Ui,
    mut galley: Arc<egui::Galley>,
    range: Option<Range<usize>>,
) -> Arc<egui::Galley> {
    if let Some(range) = range {
        let length = galley.job.text.chars().count();
        let cursor = CCursorRange::two(
            CCursor::new(range.start.min(length)),
            CCursor::new(range.end.min(length)),
        );
        egui::text_selection::visuals::paint_text_selection(
            &mut galley,
            ui.visuals(),
            &cursor,
            None,
        );
    }
    galley
}

/// 创建共享的可视化文字编辑控件，失焦时保持既有选区的绘制，不抢夺菜单或对话框焦点。
pub(super) fn text_edit(
    ui: &mut egui::Ui,
    leaf: &super::model::Leaf,
    text: &mut String,
    id: egui::Id,
    size: f32,
    retained: Option<Range<usize>>,
    document_selection: bool,
    singleline: bool,
    alignment: egui::Align,
) -> egui::text_edit::TextEditOutput {
    let mut layouter = |ui: &egui::Ui, buffer: &dyn egui::TextBuffer, width: f32| {
        let mut copy = leaf.clone();
        if copy.text != buffer.as_str() {
            copy.replace_text(buffer.as_str().to_owned());
        }
        let job = super::layout(&copy, ui, size, width);
        let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
        let range = if !document_selection && ui.memory(|memory| memory.has_focus(id)) {
            None
        } else {
            retained.clone()
        };
        highlight(ui, galley, range)
    };
    let edit = if singleline {
        egui::TextEdit::singleline(text)
    } else {
        egui::TextEdit::multiline(text)
    };
    let output = edit
        .id(id)
        .desired_width(f32::INFINITY)
        .desired_rows(1)
        .align(egui::Align2([alignment, egui::Align::TOP]))
        .frame(egui::Frame::NONE)
        .hint_text("在这里输入…")
        .layouter(&mut layouter)
        .show(ui);
    super::hyperlinks::interact(ui, leaf, &output);
    output
}
