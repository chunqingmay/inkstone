use super::model::{Leaf, Marks};

pub const BOUNDARY: &str = "<!--inkstone:format-->";

/// 转义纯文字中的 Markdown 标记及实体起始符，避免输入 &copy; 后变成其他字符。
fn escape(text: &str) -> String {
    let mut result = String::new();
    for character in text.chars() {
        if character == '&' {
            result.push_str("&amp;");
            continue;
        }
        if "\\`*_[]<>~|#!+-{}.".contains(character) {
            result.push('\\');
        }
        result.push(character);
    }
    result
}

/// 编码格式相同且不含换行的文字段，代码边缘空白不参与强调分隔符。
fn run(text: &str, marks: &Marks) -> String {
    let body = text.trim();
    if body.is_empty() {
        return text.to_owned();
    }
    let left = text.len() - text.trim_start().len();
    let right = text.trim_end().len();
    let mut value = if marks.code {
        let fence = "`".repeat(body.split(|c| c != '`').map(str::len).max().unwrap_or(0) + 1);
        let padding = if body.starts_with('`') || body.ends_with('`') {
            " "
        } else {
            ""
        };
        format!("{fence}{padding}{body}{padding}{fence}")
    } else {
        escape(body)
    };
    if marks.bold {
        value = format!("**{value}**");
    }
    if marks.italic {
        value = format!("*{value}*");
    }
    if marks.strike {
        value = format!("~~{value}~~");
    }
    if let Some(url) = &marks.link {
        let url = url
            .replace('&', "&amp;")
            .replace('>', "%3E")
            .replace('<', "%3C")
            .replace('\n', "%0A");
        value = format!("[{value}](<{url}>)");
    }
    format!("{}{value}{}", &text[..left], &text[right..])
}

/// 生成候选 Markdown；需要时在不含空白的格式边界插入零显示注释，阻止分隔符串联和误判。
fn candidate(leaf: &Leaf, guarded: bool) -> String {
    let chars: Vec<_> = leaf.text.chars().collect();
    let mut output = String::new();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '\n' {
            output.push_str("  \n");
            index += 1;
            continue;
        }
        let start = index;
        while index < chars.len() && chars[index] != '\n' && leaf.marks[index] == leaf.marks[start]
        {
            index += 1;
        }
        if guarded
            && start > 0
            && !chars[start - 1].is_whitespace()
            && !chars[start].is_whitespace()
        {
            output.push_str(BOUNDARY);
        }
        output.push_str(&run(
            &chars[start..index].iter().collect::<String>(),
            &leaf.marks[start],
        ));
    }
    output
}

/// 把候选放在普通段落上下文中重新解析，核对可见文字及非空白字符格式，禁止符号漏入正文。
pub fn equivalent(leaf: &Leaf, encoded: &str) -> bool {
    let wrapped = format!("x {encoded} z");
    let parsed = super::model::parse(&wrapped);
    let visible = parsed
        .iter()
        .map(|leaf| leaf.text.as_str())
        .collect::<Vec<_>>()
        .join("\n\n");
    if visible != format!("x {} z", leaf.text) {
        return false;
    }
    let marks: Vec<_> = parsed.iter().flat_map(|leaf| leaf.marks.iter()).collect();
    if marks.len() != leaf.marks.len() + 4 {
        return false;
    }
    leaf.text
        .chars()
        .zip(&leaf.marks)
        .zip(&marks[2..marks.len() - 2])
        .all(|((ch, expected), actual)| ch.is_whitespace() || expected == *actual)
}

/// 优先输出简洁 Markdown；语义核对失败时使用边界保护，不加入可见分隔字符或改写文字。
pub fn encode(leaf: &Leaf) -> String {
    let plain = candidate(leaf, false);
    if equivalent(leaf, &plain) {
        plain
    } else {
        candidate(leaf, true)
    }
}
