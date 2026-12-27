use super::*;
use crate::copy_html::*;

// ---- The rendered half of a text copy ----

#[test]
fn plain_text_has_no_rendered_twin() {
    for plain in [
        "just a sentence, nothing special",
        "two lines\nof plain words",
        "snake_case_name and another_one",
        "fill {?name} and {?other_name}",
        "a_b_c and x_y",
    ] {
        assert_eq!(markdown_to_html(plain), None, "{plain}");
        assert!(!has_markdown(plain), "{plain}");
    }
    assert_eq!(markdown_to_html(""), None);
}

#[test]
fn markdown_renders_blocks_and_inline_marks() {
    let html = markdown_to_html("# Title\n\nSome **bold** and *soft* and `code`.\n\n- one\n- two\n\n1. first\n\n> quoted\n\n---").unwrap();
    assert!(html.contains("<h1>Title</h1>"), "{html}");
    assert!(html.contains("<p>Some <strong>bold</strong> and <em>soft</em> and <code>code</code>.</p>"), "{html}");
    assert!(html.contains("<ul><li>one</li><li>two</li></ul>"), "{html}");
    assert!(html.contains("<ol><li>first</li></ol>"), "{html}");
    assert!(html.contains("<blockquote>quoted</blockquote>"), "{html}");
    assert!(html.contains("<hr>"), "{html}");
}

#[test]
fn a_wrapped_paragraph_keeps_its_line_breaks() {
    assert_eq!(markdown_to_html("**a**\nsecond line").unwrap(), "<p><strong>a</strong><br>second line</p>");
}

#[test]
fn fenced_code_is_kept_verbatim_and_escaped() {
    let html = markdown_to_html("```js\nlet a = \"<b>\" && 1;\n**not bold**\n```").unwrap();
    assert_eq!(html, "<pre><code>let a = &quot;&lt;b&gt;&quot; &amp;&amp; 1;\n**not bold**</code></pre>");
}

#[test]
fn typed_markup_never_comes_out_as_markup() {
    let html = markdown_to_html("**x** <script>alert(1)</script> <img src=x onerror=y>").unwrap();
    assert!(!html.contains("<script") && !html.contains("<img"), "{html}");
    assert!(html.contains("&lt;script&gt;"), "{html}");
}

#[test]
fn a_link_keeps_its_label_and_loses_its_target() {
    let html = markdown_to_html("see [the docs](https://example.com/x) now").unwrap();
    assert_eq!(html, "<p>see the docs now</p>");
    assert!(!html.contains("href") && !html.contains("example.com"));
}

#[test]
fn underscore_emphasis_needs_word_boundaries() {
    assert_eq!(
        markdown_to_html("_soft_ and snake_case_name\n\n- x").unwrap(),
        "<p><em>soft</em> and snake_case_name</p><ul><li>x</li></ul>"
    );
}

#[test]
fn text_too_long_to_render_stays_text_only() {
    let long = format!("**b** {}", "x".repeat(100_001));
    assert_eq!(markdown_to_html(&long), None);
}

// Real clipboard access is one shared OS resource: serialised through the same lock as the
// other clipboard tests.
#[cfg(windows)]
fn html_on_clipboard() -> bool {
    let fmt = clipboard_win::formats::Html::new().expect("html format");
    clipboard_win::is_format_avail(fmt.code())
}

#[cfg(windows)]
#[test]
#[ignore = "writes the real clipboard; run on the VM with --ignored"]
fn real_clipboard_a_markdown_copy_puts_text_and_html_on_the_clipboard() {
    let _guard = CLIPBOARD_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let text = "## Plan\n\n- **first** step";
    assert!(write_text(text, single_write(text, false)));
    let read_back = arboard::Clipboard::new().and_then(|mut c| c.get_text()).unwrap_or_default();
    assert_eq!(read_back, text, "the text format stays the Markdown source");
    assert!(html_on_clipboard(), "a Markdown prompt also carries the HTML format");
}

#[cfg(windows)]
#[test]
#[ignore = "writes the real clipboard; run on the VM with --ignored"]
fn real_clipboard_a_plain_copy_puts_text_only_on_the_clipboard() {
    let _guard = CLIPBOARD_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let text = "nothing to render here";
    assert!(write_text(text, single_write(text, false)));
    let read_back = arboard::Clipboard::new().and_then(|mut c| c.get_text()).unwrap_or_default();
    assert_eq!(read_back, text);
    assert!(!html_on_clipboard(), "plain text carries no HTML format");
}

#[test]
fn task_list_markers_become_check_boxes() {
    let html = markdown_to_html("- [ ] open\n- [x] done\n- plain").unwrap();
    assert!(html.contains("<li>\u{2610} open</li>"), "{html}");
    assert!(html.contains("<li>\u{2611} done</li>"), "{html}");
    assert!(html.contains("<li>plain</li>"), "{html}");
    assert!(!html.contains("[ ]") && !html.contains("[x]"), "{html}");
}

#[test]
fn a_chain_keeps_an_empty_paragraph_between_its_prompts() {
    let parts = vec!["1. one\n2. two".to_string(), "plain <b> text\nsecond line".to_string(), "**bold**".to_string()];
    let html = chain_html(&parts).expect("a chain with Markdown renders");
    assert_eq!(html.matches("<p><br></p>").count(), 2, "{html}");
    assert!(html.starts_with("<ol>"), "{html}");
    assert!(html.contains("<p>plain &lt;b&gt; text<br>second line</p>"), "{html}");
    assert!(html.ends_with("<p><strong>bold</strong></p>"), "{html}");
}

#[test]
fn a_chain_without_markdown_stays_text_only() {
    let parts = vec!["first".to_string(), "second".to_string()];
    assert_eq!(chain_html(&parts), None);
}

#[test]
fn a_blank_line_between_items_keeps_one_numbered_list() {
    let html = markdown_to_html("1. a\n\n2. b\n\n   more\n3. c").unwrap();
    assert_eq!(html, "<ol><li>a</li><li>b<br>more</li><li>c</li></ol>");
    assert_eq!(markdown_to_html("- a\n\ntext").unwrap(), "<ul><li>a</li></ul><p>text</p>");
    assert_eq!(markdown_to_html("5. x\n6. y").unwrap(), "<ol start=\"5\"><li>x</li><li>y</li></ol>");
}

#[test]
fn a_fence_with_a_title_ends_at_its_closing_fence() {
    let html = markdown_to_html("```js title\n# a\n```\ntext").unwrap();
    assert_eq!(html, "<pre><code># a</code></pre><p>text</p>");
}

#[test]
fn a_marker_beside_a_space_is_plain_text() {
    assert_eq!(markdown_to_html("2 * 3 * 4"), None);
    assert_eq!(markdown_to_html("*.js and *.ts"), None);
    assert_eq!(markdown_to_html("2 * 3 and *four*").unwrap(), "<p>2 * 3 and <em>four</em></p>");
}
