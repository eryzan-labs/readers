# eldoc JSON format, version 1

This document describes the JSON written by `Document::to_json` and read by
`Document::from_json`. Tools in any language can produce or consume it.

## Rules

- Text is UTF-8.
- Fields that are empty or unknown are left out. Readers must treat a missing field
  as empty (`null`, `[]` or the documented default).
- Every object that can take several forms has a `"type"` field in `snake_case`.
- Readers should ignore fields they do not recognise.
- A change that would break existing readers increases `version`.

## Document

```json
{
  "format": "eldoc",
  "version": 1,
  "meta": { "title": "Handbook", "language": "en" },
  "blocks": [ ... ]
}
```

| Field | Type | Notes |
|---|---|---|
| `format` | string | Always `"eldoc"`. |
| `version` | integer | `1` for this specification. |
| `meta` | object | Optional. Fields: `title`, `author`, `date` (ISO 8601 preferred), `source` (URL or path), `language` (e.g. `en`), `media_type` (e.g. `application/pdf`). All optional strings. |
| `blocks` | array of Block | Content in reading order. |

## Block

Every block has a `type`, the fields for that type, and two optional fields:

| Field | Type | Notes |
|---|---|---|
| `origin` | Origin | Where the block came from in the original file. |
| `flags` | array of Flag | Warnings from the reader. |

| `type` | Fields |
|---|---|
| `heading` | `level` (1–6), `content` (array of Inline) |
| `paragraph` | `content` (array of Inline) |
| `list` | `ordered` (boolean), `items` (array of `{ "blocks": [Block] }`) |
| `table` | `header_rows` (integer, default 0), `rows` (array of arrays of Cell) |
| `code` | `text` (string), `language` (optional string) |
| `quote` | `blocks` (array of Block) |
| `image` | `alt` (string), `src` (optional string), `caption` (optional string) |
| `page_break` | none |

A **Cell** is `{ "content": [Inline], "col_span": 1, "row_span": 1 }`. Spans default to 1
and are left out when 1.

## Inline

| `type` | Fields |
|---|---|
| `text` | `text` (string) |
| `strong` | `content` (array of Inline) |
| `emphasis` | `content` (array of Inline) |
| `code` | `code` (string) |
| `link` | `content` (array of Inline), `url` (string) |
| `line_break` | none |

## Origin

| `type` | Fields |
|---|---|
| `page` | `page` (integer, from 1) |
| `slide` | `slide` (integer, from 1) |
| `cells` | `sheet` (string), `range` (string, e.g. `A1:D20`) |
| `html` | `path` (string, CSS-style path to the element) |
| `line` | `line` (integer, from 1) |

## Flag

| `type` | Meaning |
|---|---|
| `scanned` | The page is an image with no text layer. |
| `complex_layout` | Reading order may be wrong. |
| `broken_table` | Table structure may be wrong. |
| `other` | `message` (string) describes the problem. |

## Example

```json
{
  "format": "eldoc",
  "version": 1,
  "meta": { "title": "T" },
  "blocks": [
    {
      "type": "heading",
      "level": 2,
      "content": [{ "type": "text", "text": "Hi" }],
      "origin": { "type": "page", "page": 3 }
    }
  ]
}
```
