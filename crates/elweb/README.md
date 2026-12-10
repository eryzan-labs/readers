# elweb

Clean main text from web pages. Part of [Eryzan readers](https://github.com/eryzanlabs/readers).

elweb finds the main content of an HTML page and drops everything else: navigation,
headers and footers, sidebars, cookie banners, share buttons, comments, related links,
ads and hidden elements. It keeps headings, paragraphs, lists, tables, code blocks, quotes,
images and links, and reads the page's title, author, date and language.

The result is an [`eldoc`](../eldoc) document, ready to turn into Markdown, plain text,
JSON or search-ready chunks.

## Example

```rust
let html = std::fs::read_to_string("page.html")?;
let doc = elweb::extract_from(&html, "https://example.com/blog/post");

println!("{:?}", doc.meta.title);
println!("{}", doc.to_markdown());
```

Try it on a saved page:

```bash
cargo run -p elweb --example show -- page.html https://example.com/blog/post
```

## How it works

1. **Clean:** elements that never hold main content (scripts, styles, forms, `nav`,
   `aside`, `footer`, hidden elements, ARIA landmarks for navigation) are skipped, as are
   elements whose class or id names mark them as comments, sharing, cookies, ads and so on.
2. **Score:** every paragraph-like block with real text gives points to the elements
   that contain it. Long text and commas add points; links take them away.
3. **Choose:** the highest-scoring container is the main content. If a sibling scores
   well too, their shared parent is used.
4. **Convert:** the chosen content becomes eldoc blocks. Relative links and image paths
   become full URLs when the page address is known.
5. **Metadata:** Open Graph and article tags, JSON-LD structured data, standard `<meta>`
   tags, then the page itself.

## Scope

elweb works on HTML you already have. It does not download pages, log in or run
JavaScript. Pages that build their content with JavaScript need to be rendered by a
browser first; pass the rendered HTML to elweb.

## License

Licensed under either of [Apache License 2.0](../../LICENSE-APACHE) or [MIT](../../LICENSE-MIT), at your option.
