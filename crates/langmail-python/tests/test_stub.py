"""Checks that `langmail.pyi` matches the built module's names, kinds and signatures."""

import subprocess
import sys
from pathlib import Path

import pytest

ALLOWLIST = Path(__file__).with_name("stubtest_allowlist.txt")


def test_stub_matches_module():
    # CI installs mypy once https://github.com/langmail/langmail/issues/80 lands.
    pytest.importorskip("mypy.stubtest")
    result = subprocess.run(
        [sys.executable, "-m", "mypy.stubtest", "langmail", "--allowlist", str(ALLOWLIST)],
        capture_output=True,
        text=True,
    )
    assert result.returncode == 0, result.stdout + result.stderr
