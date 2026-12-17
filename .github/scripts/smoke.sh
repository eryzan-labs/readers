#!/usr/bin/env bash
# Check a release archive: unpack it, run each command and read a small PDF
# with the bundled PDFium only.
#
#   smoke.sh <archive>
set -euo pipefail

archive=$1
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

case "$archive" in
  *.zip)
    # 7-Zip is a Windows program there, so it gets Windows paths.
    win() { cygpath -w "$1" 2>/dev/null || echo "$1"; }
    7z x -bso0 "$(win "$archive")" -o"$(win "$work")"; exe=.exe ;;
  *)     tar -xzf "$archive" -C "$work"; exe="" ;;
esac
dirs=("$work"/readers-*)
dir=${dirs[0]}

for cmd in elweb eloffice elpdf; do
  "$dir/$cmd$exe" --version
done

# A one-page PDF saying "Hello from the readers".
cat > "$work/hello.pdf" <<'EOF'
%PDF-1.4
1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj
2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj
3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792]
  /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >> endobj
4 0 obj << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> endobj
5 0 obj << /Length 52 >> stream
BT /F1 12 Tf 72 720 Td (Hello from the readers) Tj ET
endstream endobj
trailer << /Root 1 0 R >>
%%EOF
EOF

# Clear any PDFium set for the tests, so only the bundled library is used.
text=$(env -u ELPDF_PDFIUM "$dir/elpdf$exe" "$work/hello.pdf")
echo "$text"
[[ "$text" == *"Hello from the readers"* ]] || { echo "elpdf did not read the PDF" >&2; exit 1; }

echo '<html><body><article><h1>Title</h1><p>Some text to keep.</p></article></body></html>' \
  > "$work/page.html"
"$dir/elweb$exe" "$work/page.html" | grep -q "Some text to keep"
echo "ok: $(basename "$archive")"
