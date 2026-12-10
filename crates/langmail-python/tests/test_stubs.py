"""Checks that `langmail.pyi` matches the compiled module it describes.

The stub is parsed with `ast`, so a missing or extra name, a different
parameter list or a different docstring fails here before it ships.
"""

import ast
import inspect
import types
from pathlib import Path

import langmail
import pytest

STUB_PATH = Path(__file__).resolve().parent.parent / "langmail.pyi"
STUB = ast.parse(STUB_PATH.read_text(encoding="utf-8"))

STUB_CLASSES = {n.name: n for n in STUB.body if isinstance(n, ast.ClassDef)}
STUB_FUNCTIONS = {n.name: n for n in STUB.body if isinstance(n, ast.FunctionDef)}

RUNTIME_NAMES = {
    name
    for name, value in vars(langmail).items()
    if not name.startswith("_") and not isinstance(value, types.ModuleType)
}


def runtime_doc(obj):
    return inspect.cleandoc(obj.__doc__) if obj.__doc__ else None


def stub_params(func):
    """(name, kind, default) for each parameter of a stub function."""
    args = func.args
    positional = args.posonlyargs + args.args
    defaults = [None] * (len(positional) - len(args.defaults)) + args.defaults
    params = []
    for i, (arg, default) in enumerate(zip(positional, defaults)):
        kind = (
            inspect.Parameter.POSITIONAL_ONLY
            if i < len(args.posonlyargs)
            else inspect.Parameter.POSITIONAL_OR_KEYWORD
        )
        params.append(
            (
                arg.arg,
                kind,
                inspect.Parameter.empty if default is None else ast.literal_eval(default),
            )
        )
    if args.vararg or args.kwonlyargs or args.kwarg:
        raise AssertionError(f"{func.name}: extend stub_params for *args/**kwargs")
    return params


def runtime_params(obj):
    return [(p.name, p.kind, p.default) for p in inspect.signature(obj).parameters.values()]


def class_members(cls):
    """Non-dunder members of a stub class: name -> (node, docstring)."""
    members = {}
    body = cls.body
    for i, node in enumerate(body):
        following = body[i + 1] if i + 1 < len(body) else None
        if (
            isinstance(node, ast.AnnAssign)
            and isinstance(node.target, ast.Name)
            and not node.target.id.startswith("__")
        ):
            doc = None
            if (
                isinstance(following, ast.Expr)
                and isinstance(following.value, ast.Constant)
                and isinstance(following.value.value, str)
            ):
                doc = inspect.cleandoc(following.value.value)
            members[node.target.id] = (node, doc)
        elif isinstance(node, ast.FunctionDef) and not node.name.startswith("__"):
            members[node.name] = (node, ast.get_docstring(node))
    return members


def is_classvar(node):
    annotation = node.annotation
    return isinstance(annotation, ast.Subscript) and getattr(
        annotation.value, "id", None
    ) == "ClassVar"


def test_module_docstring_matches():
    assert ast.get_docstring(STUB) == runtime_doc(langmail)


def test_stub_declares_exactly_the_exported_names():
    assert set(STUB_CLASSES) | set(STUB_FUNCTIONS) == RUNTIME_NAMES


def test_stub_all_lists_the_exported_names():
    stub_all = next(
        ast.literal_eval(n.value)
        for n in STUB.body
        if isinstance(n, ast.Assign) and [ast.unparse(t) for t in n.targets] == ["__all__"]
    )
    assert sorted(stub_all) == sorted(RUNTIME_NAMES)


@pytest.mark.parametrize("name", sorted(STUB_FUNCTIONS))
def test_function_matches(name):
    func = getattr(langmail, name)
    stub = STUB_FUNCTIONS[name]
    assert stub_params(stub) == runtime_params(func)
    assert ast.get_docstring(stub) == runtime_doc(func)


@pytest.mark.parametrize("name", sorted(STUB_CLASSES))
def test_class_matches(name):
    cls = getattr(langmail, name)
    stub = STUB_CLASSES[name]

    assert ast.get_docstring(stub) == runtime_doc(cls)
    assert [ast.unparse(b) for b in stub.bases] == [
        b.__name__ for b in cls.__bases__ if b is not object
    ]

    init = next(
        (
            n
            for n in stub.body
            if isinstance(n, ast.FunctionDef) and n.name in ("__init__", "__new__")
        ),
        None,
    )
    if issubclass(cls, BaseException):
        assert init is None
    elif init is None:
        # No constructor in the stub: the runtime refuses to build one too.
        with pytest.raises(TypeError):
            cls()
    else:
        assert stub_params(init)[1:] == runtime_params(cls)

    members = class_members(stub)
    runtime_members = {
        k for k in vars(cls) if not k.startswith("__") and not k.startswith("_")
    }
    assert set(members) == runtime_members

    instance = cls() if init is not None else None
    for member, (node, doc) in members.items():
        value = vars(cls)[member]
        if isinstance(node, ast.AnnAssign) and is_classvar(node):
            # Enum variant: an instance of the class, documented in the stub only.
            assert isinstance(value, cls), member
            continue
        assert doc == runtime_doc(value), member
        if isinstance(node, ast.AnnAssign):
            # A plain annotated attribute promises it can be set.
            assert instance is not None, member
            setattr(instance, member, getattr(instance, member))


def test_classvar_variants_document_themselves():
    for cls in STUB_CLASSES.values():
        for member, (node, doc) in class_members(cls).items():
            if isinstance(node, ast.AnnAssign) and is_classvar(node):
                assert doc, f"{cls.name}.{member} has no docstring"
