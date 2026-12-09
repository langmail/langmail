"""Token comparison: Python's stdlib `email` + `html2text` against langmail.

Run it with `bench/run.sh`, which builds the local binding first (see
`bench/README.md`). Prints a Markdown table of o200k_base token counts per
fixture, or with `--show <fixture>` both outputs for one fixture.
"""

import argparse
import email
import platform
import sys
from email import policy
from importlib.metadata import version
from pathlib import Path

import html2text
import tiktoken

import langmail

ROOT = Path(__file__).resolve().parent.parent
CORPUS_DIRS = [ROOT / "fixtures", ROOT / "bench" / "corpus"]
HEADERS = ["From", "To", "Subject", "Date"]  # what to_llm_context prints


def diy(raw: bytes) -> str:
    """The do-it-yourself baseline: stdlib parsing, the preferred body, html2text."""
    msg = email.message_from_bytes(raw, policy=policy.default)
    lines = [f"{name}: {msg[name]}" for name in HEADERS if msg[name] is not None]
    part = msg.get_body(("html", "plain"))  # HTML first, as the default; never the related container
    body = ""
    if part is not None:
        try:
            body = part.get_content()
        except (LookupError, UnicodeError):  # unknown or broken charset
            body = (part.get_payload(decode=True) or b"").decode("utf-8", "replace")
        if part.get_content_subtype() == "html":
            body = html2text.html2text(body)
    return "\n".join(lines) + "\n\n" + body


def with_langmail(raw: bytes) -> str:
    return langmail.to_llm_context(langmail.preprocess(raw))


def fixtures() -> list[Path]:
    return sorted(
        (p for d in CORPUS_DIRS for p in d.glob("*.eml")), key=lambda p: p.name
    )


def table() -> None:
    enc = tiktoken.get_encoding("o200k_base")
    count = lambda text: len(enc.encode(text))
    print(
        f"Python {platform.python_version()}, html2text {version('html2text')}, "
        f"tiktoken {version('tiktoken')} (o200k_base)\n"
    )
    print("| Fixture | stdlib + html2text | langmail | Change |")
    print("| --- | ---: | ---: | ---: |")
    total_diy = total_lm = 0
    for path in fixtures():
        raw = path.read_bytes()
        a, b = count(diy(raw)), count(with_langmail(raw))
        total_diy += a
        total_lm += b
        print(f"| `{path.relative_to(ROOT)}` | {a:,} | {b:,} | {change(a, b)} |")
    print(
        f"| **Total** | **{total_diy:,}** | **{total_lm:,}** "
        f"| **{change(total_diy, total_lm)}** |"
    )


def change(before: int, after: int) -> str:
    return f"{(after - before) / before:+.0%}" if before else "n/a"


def show(name: str) -> None:
    matches = [p for p in fixtures() if p.name in (name, f"{name}.eml")]
    if not matches:
        sys.exit(f"No fixture named {name!r}")
    raw = matches[0].read_bytes()
    print("=== stdlib + html2text ===")
    print(diy(raw))
    print("=== langmail ===")
    print(with_langmail(raw))


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--show", metavar="FIXTURE", help="print both outputs")
    args = parser.parse_args()
    show(args.show) if args.show else table()


if __name__ == "__main__":
    main()
