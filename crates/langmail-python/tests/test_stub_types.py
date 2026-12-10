"""Checks the types `langmail.pyi` declares against the values the module returns.

`mypy.stubtest` (`test_stub.py`) cannot see the type of a PyO3 getter, so a
field narrowed from `Optional[str]` to `str` would pass it. Here every field
of every stub class is read from real results, the fixtures in `fixtures/`
plus a few synthetic messages, and each value must match the field's
annotation. Every field must be seen both as `None` (if the stub allows it)
and as a value, so narrowing or widening a field fails.
"""

import ast
from pathlib import Path

import langmail
import pytest

REPO = Path(__file__).resolve().parents[3]
STUB = ast.parse(
    (Path(__file__).resolve().parent.parent / "langmail.pyi").read_text(encoding="utf-8")
)

# Messages for the `None` cases no fixture produces: no headers at all, and
# a quoted reply whose attribution has no date.
SYNTHETIC = [
    b"\r\nJust a body.\r\n",
    (
        b"From: alice@example.com\r\n"
        b"Content-Type: text/html; charset=utf-8\r\n"
        b"\r\n"
        b"<div>Sounds good.</div>"
        b'<div class="gmail_quote">'
        b'<div class="gmail_attr">Bob &lt;bob@example.com&gt; wrote:</div>'
        b'<blockquote class="gmail_quote">Lunch tomorrow?</blockquote>'
        b"</div>\r\n"
    ),
]


def is_classvar(annotation):
    return isinstance(annotation, ast.Subscript) and getattr(
        annotation.value, "id", None
    ) == "ClassVar"


def stub_fields(cls):
    """Field name -> annotation: properties and settable attributes."""
    fields = {}
    for node in cls.body:
        if (
            isinstance(node, ast.FunctionDef)
            and any(getattr(d, "id", None) == "property" for d in node.decorator_list)
        ):
            fields[node.name] = node.returns
        elif (
            isinstance(node, ast.AnnAssign)
            and isinstance(node.target, ast.Name)
            and not node.target.id.startswith("__")
            and not is_classvar(node.annotation)
        ):
            fields[node.target.id] = node.annotation
    return fields


STUB_FIELDS = {
    node.name: stub_fields(node)
    for node in STUB.body
    if isinstance(node, ast.ClassDef) and stub_fields(node)
}


def allows_none(annotation):
    if isinstance(annotation, ast.Constant):
        return annotation.value is None
    if isinstance(annotation, ast.Subscript) and annotation.value.id == "Optional":
        return True
    if isinstance(annotation, ast.BinOp) and isinstance(annotation.op, ast.BitOr):
        return allows_none(annotation.left) or allows_none(annotation.right)
    return False


def annotation_is_list(annotation):
    if isinstance(annotation, ast.Subscript):
        if annotation.value.id == "Optional":
            return annotation_is_list(annotation.slice)
        return annotation.value.id in ("list", "List")
    if isinstance(annotation, ast.BinOp):
        return annotation_is_list(annotation.left) or annotation_is_list(annotation.right)
    return False


def matches(value, annotation):
    """Whether `value` is of the type `annotation` (a stub AST node) names."""
    if isinstance(annotation, ast.Constant) and annotation.value is None:
        return value is None
    if isinstance(annotation, ast.BinOp) and isinstance(annotation.op, ast.BitOr):
        return matches(value, annotation.left) or matches(value, annotation.right)
    if isinstance(annotation, ast.Subscript):
        generic = annotation.value.id
        if generic == "Optional":
            return value is None or matches(value, annotation.slice)
        if generic in ("list", "List"):
            return isinstance(value, list) and all(
                matches(item, annotation.slice) for item in value
            )
        raise AssertionError(f"extend matches() for {ast.unparse(annotation)}")
    if isinstance(annotation, ast.Name):
        name = annotation.id
        if name == "bool":
            return isinstance(value, bool)
        if name == "int":
            return isinstance(value, int) and not isinstance(value, bool)
        if name == "float":
            return isinstance(value, float)
        if name == "str":
            return isinstance(value, str)
        if name in STUB_FIELDS or hasattr(langmail, name):
            return type(value) is getattr(langmail, name)
    raise AssertionError(f"extend matches() for {ast.unparse(annotation)}")


def results():
    """Every `ProcessedEmail` the corpus gives, with where it came from."""
    for path in sorted((REPO / "fixtures").glob("*.eml")):
        raw = path.read_bytes()
        yield path.name, langmail.preprocess(raw)
        yield f"{path.name} (keep quotes)", langmail.preprocess_with_options(
            raw, langmail.PreprocessOptions(strip_quotes=False)
        )
    for path in sorted((REPO / "fixtures" / "adapters" / "gmail").glob("*.json")):
        yield path.name, langmail.preprocess_gmail(path.read_text(encoding="utf-8"))
    for i, raw in enumerate(SYNTHETIC):
        yield f"synthetic #{i}", langmail.preprocess(raw)


def instances():
    """(source, object) for every object of a stub class the corpus reaches."""
    seen = [("PreprocessOptions()", langmail.PreprocessOptions())]
    seen.append(("LlmContextOptions()", langmail.LlmContextOptions()))
    queue = list(results())
    while queue:
        source, obj = queue.pop()
        seen.append((source, obj))
        for field in STUB_FIELDS.get(type(obj).__name__, {}):
            value = getattr(obj, field)
            for item in value if isinstance(value, list) else [value]:
                if type(item).__name__ in STUB_FIELDS:
                    queue.append((f"{source} .{field}", item))
    return seen


INSTANCES = instances()


@pytest.mark.parametrize("cls", sorted(STUB_FIELDS))
def test_field_values_match_stub_types(cls):
    objects = [(s, o) for s, o in INSTANCES if type(o).__name__ == cls]
    assert objects, f"no input reaches a {cls}"
    for field, annotation in STUB_FIELDS[cls].items():
        for source, obj in objects:
            value = getattr(obj, field)
            assert matches(value, annotation), (
                f"{cls}.{field} is {value!r} for {source}, "
                f"but the stub says {ast.unparse(annotation)}"
            )


@pytest.mark.parametrize("cls", sorted(STUB_FIELDS))
def test_corpus_covers_every_field(cls):
    """Without a `None` and a value for each field, a wrong stub type could pass."""
    objects = [o for _, o in INSTANCES if type(o).__name__ == cls]
    for field, annotation in STUB_FIELDS[cls].items():
        values = [getattr(o, field) for o in objects]
        assert any(v is not None for v in values), f"no input gives {cls}.{field} a value"
        if allows_none(annotation):
            assert any(v is None for v in values), f"no input gives {cls}.{field} None"
        if annotation_is_list(annotation):
            assert any(v for v in values), f"no input gives {cls}.{field} an item"

