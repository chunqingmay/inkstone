/// 检查 Markdown 叶节点范围，验证富文本编辑不会覆盖列表、引用及表格的结构标记。
fn main() {
    let source = "# 标题 **加粗**\n\n> 引用第一行\n> 第二行\n\n- 列表 *斜体*\n- [ ] 任务\n\n| 名称 | 内容 |\n|---|---|\n| 项目 | 测试 |\n\n```rust\nlet x = 1;\n```\n";
    for (event, range) in
        pulldown_cmark::Parser::new_ext(source, pulldown_cmark::Options::all()).into_offset_iter()
    {
        println!("{event:?} {range:?} {:?}", &source[range.clone()]);
    }
}
