use super::model::{self, Kind, Leaf};

/// 原生输入把一个文字块拆成多个块时，用临时标记解析真实落点；标记只用于计算，绝不提交源码。
pub(super) fn after_edit(
    source: &str,
    updated: &str,
    edited: &Leaf,
    original_index: usize,
    offset: usize,
) -> Option<(usize, usize)> {
    if matches!(edited.kind, Kind::Code(_)) {
        return None;
    }
    let actual = model::parse(updated);
    if actual
        .get(original_index)
        .is_some_and(|leaf| leaf.text == edited.text)
    {
        return None;
    }
    let mut marker = "\u{e000}".to_owned();
    while source.contains(&marker) || edited.text.contains(&marker) {
        marker.push('\u{e001}');
    }
    let mut tracked = edited.clone();
    let offset = offset.min(tracked.marks.len());
    tracked.edit_range(offset..offset, &marker);
    let temporary = tracked.apply(source);
    for (index, leaf) in model::parse(&temporary).into_iter().enumerate() {
        let Some(position) = leaf.text.find(&marker) else {
            continue;
        };
        let column = leaf.text[..position].chars().count();
        let without_marker = leaf.text.replacen(&marker, "", 1);
        if actual
            .get(index)
            .is_some_and(|leaf| leaf.text == without_marker)
        {
            return Some((index, column));
        }
        if without_marker.is_empty() && index == actual.len() {
            return Some((index, 0));
        }
        return None;
    }
    None
}
