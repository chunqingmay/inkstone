use super::{
    EditorState,
    multi::{self, DocumentSelection, NodeKey, Position, Span},
};
use eframe::egui::{
    self, Event, Key,
    text::{CCursor, CCursorRange},
};

impl EditorState {
    /// 在子文本框处理事件前维护整篇文档选区，统一截取跨块复制、替换和键盘导航。
    pub(super) fn begin_multi(&mut self, ui: &egui::Ui, source: &str) -> Option<String> {
        let ctx = ui.ctx();
        if !ui.is_enabled()
            || ctx.memory(|m| m.top_modal_layer().is_some())
            || self.dialog.is_some()
        {
            self.multi.spans.clear();
            return None;
        }
        self.pointer_selection(ctx);
        let focused = ctx.memory(|m| m.focused());
        let eligible = focused.is_none()
            || self
                .multi
                .spans
                .iter()
                .any(|s| Some(s.key.id(self.epoch)) == focused);
        let mut change = None;
        if eligible {
            let mut remaining = Vec::new();
            let events = ctx.input_mut(|i| std::mem::take(&mut i.events));
            let mut replacement = None;
            for event in events {
                if let Event::Key {
                    key: Key::A,
                    pressed: true,
                    modifiers,
                    ..
                } = &event
                {
                    if modifiers.command {
                        self.select_all(source);
                        continue;
                    }
                }
                if let Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = &event
                {
                    if self.navigate(*key, *modifiers, ctx) {
                        continue;
                    }
                }
                if self.multi.document.is_some() {
                    match event {
                        Event::Copy => {
                            ctx.copy_text(self.multi_text(source));
                            continue;
                        }
                        Event::Cut => {
                            ctx.copy_text(self.multi_text(source));
                            replacement = Some(String::new());
                            continue;
                        }
                        Event::Paste(value)
                        | Event::Text(value)
                        | Event::Ime(egui::ImeEvent::Commit(value)) => {
                            replacement.get_or_insert_with(String::new).push_str(&value);
                            continue;
                        }
                        Event::Ime(egui::ImeEvent::Preedit { .. }) => continue,
                        Event::Key {
                            key: Key::Backspace | Key::Delete,
                            pressed: true,
                            ..
                        } => {
                            replacement = Some(String::new());
                            continue;
                        }
                        Event::Key {
                            key: Key::Enter,
                            pressed: true,
                            ..
                        } => {
                            replacement.get_or_insert_with(String::new).push('\n');
                            continue;
                        }
                        Event::Key {
                            key: Key::Escape,
                            pressed: true,
                            ..
                        } => {
                            let position = self.multi.document.take().unwrap().focus;
                            self.set_caret(position);
                            continue;
                        }
                        _ => {}
                    }
                }
                remaining.push(event);
            }
            ctx.input_mut(|i| i.events = remaining);
            if let Some(value) = replacement {
                let value = value.replace("\r\n", "\n").replace('\r', "\n");
                change = self.replace_multi(source, &value);
                if let Some(updated) = &change {
                    let caret = self.replacement_caret(source, updated, &value);
                    self.collapse_multi(source);
                    if let Some(caret) = caret {
                        self.set_caret(caret);
                    }
                }
            }
        }
        self.multi.ranges = self
            .selected_nodes(source)
            .into_iter()
            .map(|(n, r)| (n.key, r))
            .collect();
        self.multi.spans.clear();
        change
    }

    /// 使用上帧文字几何定位拖选端点；点击功能区不会丢弃文档选区。
    fn pointer_selection(&mut self, ctx: &egui::Context) {
        let (pressed, down, released, pointer, shift) = ctx.input(|i| {
            (
                i.pointer.button_pressed(egui::PointerButton::Primary),
                i.pointer.primary_down(),
                i.pointer.button_released(egui::PointerButton::Primary),
                i.pointer.interact_pos(),
                i.modifiers.shift,
            )
        });
        let Some(pointer) = pointer else {
            return;
        };
        if pressed {
            let hit = self
                .multi
                .spans
                .iter()
                .find(|s| s.rect.intersect(s.clip).contains(pointer))
                .map(|s| Position {
                    key: s.key,
                    offset: s.galley.cursor_from_pos(pointer - s.origin).index.0,
                });
            self.multi.drag = hit;
            if let Some(position) = hit {
                let anchor = if shift {
                    self.multi
                        .document
                        .map(|s| s.anchor)
                        .or_else(|| self.native_positions(ctx).map(|p| p.0))
                } else {
                    None
                };
                self.multi.document = anchor.map(|anchor| DocumentSelection {
                    anchor,
                    focus: position,
                    entire: false,
                });
                self.selection = None;
                self.table_selection = None;
                if let Some(anchor) = anchor {
                    self.multi.drag = Some(anchor);
                }
                ctx.request_repaint();
            }
        }
        if (down || released) && !pressed {
            if let Some(anchor) = self.multi.drag {
                if let Some(position) = self.nearest_position(pointer) {
                    if position.key != anchor.key || self.multi.document.is_some() {
                        self.multi.document = Some(DocumentSelection {
                            anchor,
                            focus: position,
                            entire: false,
                        });
                        if released {
                            self.multi.pending_focus = Some(position);
                        }
                        ctx.request_repaint();
                    }
                }
            }
        }
        if released {
            self.multi.drag = None;
        }
    }

    /// 在段间空白或窗口外拖动时选择最近的文字位置，允许从下向上反向选择。
    fn nearest_position(&self, pointer: egui::Pos2) -> Option<Position> {
        let span = self.multi.spans.iter().min_by(|a, b| {
            a.rect
                .distance_sq_to_pos(pointer)
                .total_cmp(&b.rect.distance_sq_to_pos(pointer))
        })?;
        Some(Position {
            key: span.key,
            offset: span.galley.cursor_from_pos(pointer - span.origin).index.0,
        })
    }

    /// 从原生控件获取保留方向的锚点与活动端点，而不是排序后丢失方向的范围。
    fn native_positions(&self, ctx: &egui::Context) -> Option<(Position, Position)> {
        let focused = ctx.memory(|m| m.focused())?;
        let span = self
            .multi
            .spans
            .iter()
            .find(|s| s.key.id(self.epoch) == focused)?;
        let cursor = span.cursor?;
        Some((
            Position {
                key: span.key,
                offset: cursor.secondary.index.0,
            },
            Position {
                key: span.key,
                offset: cursor.primary.index.0,
            },
        ))
    }

    /// Ctrl+A 选择全文的可编辑文字；删除或替换全文时也清除被选区包围的原始结构。
    fn select_all(&mut self, source: &str) {
        let all = multi::nodes(source);
        let first = &all[0];
        let last = all
            .iter()
            .rev()
            .find(|n| !n.leaf.display.is_empty())
            .unwrap_or(first);
        let focus = Position {
            key: last.key,
            offset: last.leaf.marks.len(),
        };
        self.multi.document = Some(DocumentSelection {
            anchor: Position {
                key: first.key,
                offset: 0,
            },
            focus,
            entire: true,
        });
        self.multi.pending_focus = Some(focus);
        self.selection = None;
        self.table_selection = None;
    }

    /// 在段落边界接续方向键与 Shift 选区；已有全局选区时保持同一锚点扩展。
    fn navigate(&mut self, key: Key, modifiers: egui::Modifiers, ctx: &egui::Context) -> bool {
        if !matches!(
            key,
            Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown | Key::Home | Key::End
        ) {
            return false;
        }
        let global = self.multi.document;
        let Some((anchor, focus)) = global
            .map(|s| (s.anchor, s.focus))
            .or_else(|| self.native_positions(ctx))
        else {
            return false;
        };
        let Some(index) = self.multi.spans.iter().position(|s| s.key == focus.key) else {
            return false;
        };
        let span = &self.multi.spans[index];
        let cursor = CCursor::new(focus.offset);
        let count = span.galley.job.text.chars().count();
        let layout = span.galley.layout_from_cursor(cursor);
        let previous = matches!(key, Key::ArrowLeft | Key::ArrowUp | Key::Home);
        if global.is_some()
            && !modifiers.shift
            && !modifiers.command
            && matches!(key, Key::ArrowLeft | Key::ArrowRight)
        {
            let anchor_index = self
                .multi
                .spans
                .iter()
                .position(|s| s.key == anchor.key)
                .unwrap_or(index);
            let (start, end) = if (anchor_index, anchor.offset) <= (index, focus.offset) {
                (anchor, focus)
            } else {
                (focus, anchor)
            };
            self.multi.document = None;
            self.set_caret(if previous { start } else { end });
            self.multi.scroll_focus = true;
            ctx.request_repaint();
            return true;
        }
        let at_edge = match key {
            Key::ArrowLeft => focus.offset == 0,
            Key::ArrowRight => focus.offset >= count,
            Key::ArrowUp => layout.row == 0,
            Key::ArrowDown => layout.row + 1 >= span.galley.rows.len(),
            _ => modifiers.command,
        };
        if global.is_none() && !at_edge {
            return false;
        }
        if global.is_none() && !modifiers.shift && anchor != focus {
            return false;
        }
        let target = if modifiers.command && matches!(key, Key::Home | Key::End) {
            let end = if previous {
                self.multi.spans.first()
            } else {
                self.multi.spans.last()
            }
            .unwrap();
            Position {
                key: end.key,
                offset: if previous {
                    0
                } else {
                    end.galley.job.text.chars().count()
                },
            }
        } else if at_edge
            && matches!(
                key,
                Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown
            )
        {
            let next = if previous {
                index.checked_sub(1)
            } else {
                Some(index + 1)
            };
            let Some(next) = next.and_then(|i| self.multi.spans.get(i)) else {
                return global.is_some();
            };
            let offset = if matches!(key, Key::ArrowLeft | Key::ArrowRight) {
                if previous {
                    next.galley.job.text.chars().count()
                } else {
                    0
                }
            } else {
                let x =
                    span.origin.x + span.galley.pos_from_cursor(cursor).center().x - next.origin.x;
                let y = if previous {
                    next.galley.rect.height() - 1.0
                } else {
                    0.0
                };
                next.galley.cursor_from_pos(egui::vec2(x, y)).index.0
            };
            Position {
                key: next.key,
                offset,
            }
        } else {
            let cursor = match key {
                Key::ArrowLeft => span.galley.cursor_left_one_character(&cursor),
                Key::ArrowRight => span.galley.cursor_right_one_character(&cursor),
                Key::ArrowUp => span.galley.cursor_up_one_row(&cursor, None).0,
                Key::ArrowDown => span.galley.cursor_down_one_row(&cursor, None).0,
                Key::Home => span.galley.cursor_begin_of_row(&cursor),
                Key::End => span.galley.cursor_end_of_row(&cursor),
                _ => cursor,
            };
            Position {
                key: focus.key,
                offset: cursor.index.0,
            }
        };
        if modifiers.shift {
            self.multi.document = Some(DocumentSelection {
                anchor,
                focus: target,
                entire: false,
            });
            self.multi.pending_focus = Some(target);
        } else {
            self.multi.document = None;
            self.set_caret(target);
        }
        self.multi.scroll_focus = true;
        ctx.request_repaint();
        true
    }

    /// 收集真实文字布局供下一帧命中测试，并在焦点恢复后保证原生光标与全局端点一致。
    pub(super) fn register_span(
        &mut self,
        ui: &egui::Ui,
        key: NodeKey,
        output: &egui::text_edit::TextEditOutput,
    ) {
        self.multi.spans.push(Span {
            key,
            rect: output.response.rect,
            clip: ui.clip_rect(),
            origin: output.galley_pos,
            galley: output.galley.clone(),
            cursor: output.cursor_range,
        });
    }

    /// 在绘制完所有文字块后恢复焦点，避免同一输入事件被新旧两个文本框重复处理。
    pub(super) fn finish_multi(&mut self, ui: &egui::Ui) {
        if let Some(position) = self.multi.pending_focus.take() {
            let position = if self.multi.spans.iter().any(|s| s.key == position.key) {
                position
            } else {
                Position {
                    key: self
                        .multi
                        .spans
                        .last()
                        .map(|s| s.key)
                        .unwrap_or(NodeKey::Leaf(0)),
                    offset: 0,
                }
            };
            let id = position.key.id(self.epoch);
            let mut state = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
            state
                .cursor
                .set_char_range(Some(CCursorRange::one(CCursor::new(position.offset))));
            state.store(ui.ctx(), id);
            ui.memory_mut(|m| m.request_focus(id));
            if self.multi.scroll_focus {
                if let Some(span) = self.multi.spans.iter().find(|s| s.key == position.key) {
                    let rect = span
                        .galley
                        .pos_from_cursor(CCursor::new(position.offset))
                        .translate(span.origin.to_vec2());
                    ui.scroll_to_rect(rect, None);
                }
                self.multi.scroll_focus = false;
            }
            ui.ctx().request_repaint();
        }
        if self.multi.drag.is_some() && ui.input(|i| i.pointer.primary_down()) {
            if let Some(pointer) = ui.input(|i| i.pointer.interact_pos()) {
                let clip = ui.clip_rect();
                let delta = if pointer.y < clip.top() + 24.0 {
                    18.0
                } else if pointer.y > clip.bottom() - 24.0 {
                    -18.0
                } else {
                    0.0
                };
                if delta != 0.0 {
                    ui.scroll_with_delta_animation(
                        egui::vec2(0.0, delta),
                        egui::style::ScrollAnimation::none(),
                    );
                    ui.ctx().request_repaint();
                }
            }
        }
    }
}
