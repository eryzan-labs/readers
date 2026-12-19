# elweb

Clean main text from web pages. Part of [Eryzan Labs readers](https://github.com/eryzan-labs/readers).

elweb finds the main content of an HTML page and drops everything else: navigation,
headers and footers, sidebars, cookie banners, share buttons, comments, related links,
ads and hidden elements. It keeps headings, paragraphs, lists, tables, code blocks, quotes,
images and links, and reads the page's title, author, date and language.

The result is an [`eldoc`](https://crates.io/crates/eldoc) document, ready to turn into Markdown, plain text,
JSON or search-ready chunks.

## Example

Add it to your project with `cargo add elweb`.

```rust
let html = std::fs::read_to_string("page.html")?;
let doc = elweb::extract_from(&html, "https://example.com/blog/post");

println!("{:?}", doc.meta.title);
println!("{}", doc.to_markdown());
```

Read pages from the web (the `fetch` feature, on by default):

```rust
let mut fetcher = elweb::Fetcher::new();
let doc = fetcher.read("https://example.com/blog/post")?;

for url in fetcher.sitemap("https://example.com/sitemap.xml")? {
    let doc = fetcher.read(&url)?;
    println!("{}", doc.to_markdown());
}
```

Try it on a saved page:

```bash
cargo run -p elweb --example show -- page.html https://example.com/blog/post
```

## Command line

Download the command for your system from the [releases page](https://github.com/eryzan-labs/readers/releases/latest), or install it with Cargo:

```bash
cargo install elweb
```

```bash
elweb page.html                                   # Markdown
elweb https://example.com/blog/post               # a page on the web
elweb --format text page.html                     # plain text
elweb --format json --url https://example.com/post page.html   # eldoc JSON with metadata
elweb --sitemap https://example.com --list        # the pages a site lists
elweb --sitemap https://example.com/sitemap.xml --out pages     # one file per page
elweb --sitemap https://example.com --format json > site.jsonl  # one document a line
```

| Option | Meaning |
|---|---|
| `-f`, `--format` | `markdown` (default), `text` or `json` |
| `-u`, `--url` | the page's address, used to make links and images absolute |
| `-t`, `--title` | start the output with the page's title |
| `-s`, `--sitemap` | read every page in a sitemap; for a site's home page, its sitemaps are found from robots.txt |
| `--list` | with `--sitemap`: only print the pages' addresses |
| `-o`, `--out` | with `--sitemap`: write one file per page into this folder |
| `-n`, `--max-pages` | with `--sitemap`: read at most this many pages |
| `--delay` | least seconds between requests to a site (default 1) |

elweb reads a file, a page at an `http` or `https` address, or standard input when
neither is given. Saved files are read as UTF-8; pages from the web are decoded from the
character set the server or the page declares.

## Reading from the web

elweb is a polite reader:

- It obeys each site's robots.txt (RFC 9309). Rules for `elweb` apply when a site names
  it; otherwise the rules for all crawlers do. A site whose robots.txt cannot be reached
  because of a server error is not read.
- It waits between requests to the same site: one second by default, or longer when
  robots.txt asks with `Crawl-delay` (up to 30 seconds).
- It names itself in the `User-Agent` header:
  `elweb/<version> (+https://github.com/eryzan-labs/readers)`.
- Sitemaps can be XML, gzipped XML or plain text, and sitemap index files are followed.

To use elweb without any network code, turn the feature off:
`elweb = { version = "0.2", default-features = false }`.

## Quality and speed

Measured on the same machine against trafilatura 2.4.0 (F1, higher is better):

| Test set | elweb | trafilatura | elweb time per page | trafilatura time per page |
|---|---|---|---|---|
| [Article Extraction Benchmark](https://github.com/scrapinghub/article-extraction-benchmark) (181 news pages) | **0.965** | 0.960 | **1.3 ms** | 6.3 ms |
| [trafilatura evaluation set](https://github.com/adbar/trafilatura/tree/master/tests) (990 mixed pages) | 0.902 | **0.928** | **1.3 ms** | 8.0 ms |

elweb is on par with trafilatura for news articles and somewhat behind it on other page
types, such as product pages and photo galleries, at about 5 times the speed.

See [bench/](https://github.com/eryzan-labs/readers/tree/main/bench) for how to reproduce this and for notes on the method.

## How it works

1. **Clean:** elements that never hold main content (scripts, styles, forms, `nav`,
   `aside`, `footer`, hidden elements, ARIA landmarks for navigation) are skipped, as are
   elements whose class or id names mark them as comments, sharing, cookies, ads and so on.
2. **Score:** every paragraph-like block with real text, including loose text not wrapped
   in `<p>`, gives points to the elements that contain it. Long text and commas add points;
   links take them away. Class names are hints only: a wrapper holding several real
   paragraphs is kept whatever it is called.
3. **Choose:** the highest-scoring container is the main content. When several strong
   candidates share an ancestor, or an ancestor holds clearly more real prose (sites that
   put each paragraph in its own box), that ancestor is used; sibling blocks that
   continue the article are added. If the page declares a much longer article text in
   its JSON-LD data (pages built by JavaScript), that text is used instead.
4. **Convert:** the chosen content becomes eldoc blocks. Relative links and image paths
   become full URLs when the page address is known.
5. **Metadata:** Open Graph and article tags, JSON-LD structured data, standard `<meta>`
   tags, then the page itself.

## Scope

elweb does not log in to sites, crawl beyond sitemaps or run JavaScript. Pages that
build their content with JavaScript need to be rendered by a browser first; pass the
rendered HTML to elweb.

## License

Licensed under either of [Apache License 2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT), at your option.
