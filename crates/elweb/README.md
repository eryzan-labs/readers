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

## Quality and speed

On the [Article Extraction Benchmark](https://github.com/scrapinghub/article-extraction-benchmark)
(181 news and blog pages), measured on the same machine:

| Extractor | F1 | Time per page |
|---|---|---|
| **elweb 0.1.0** | **0.965** | **0.96 ms** |
| trafilatura 2.4.0 | 0.960 | 6.74 ms |

See [bench/](../../bench) for how to reproduce this and for notes on the method.

## How it works

1. **Clean:** elements that never hold main content (scripts, styles, forms, `nav`,
   `aside`, `footer`, hidden elements, ARIA landmarks for navigation) are skipped, as are
   elements whose class or id names mark them as comments, sharing, cookies, ads and so on.
2. **Score:** every paragraph-like block with real text, including loose text not wrapped
   in `<p>`, gives points to the elements that contain it. Long text and commas add points;
   links take them away. Class names are hints only: a wrapper holding several real
   paragraphs is kept whatever it is called.
3. **Choose:** the highest-scoring container is the main content. When several strong
   candidates share an ancestor, that ancestor is used; sibling blocks that continue the
   article are added.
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
