"""Strict XML `.dui` parser using Python stdlib `xml.etree.ElementTree`."""

from __future__ import annotations

import re
import xml.etree.ElementTree as ET
from collections.abc import Iterable
from pathlib import Path

from ..paths import resolve_resource_path
from .css import StyleSheet, canonical_tag, parse_stylesheet
from .dom import UIDocument, UIElement

SUPPORTED_TAGS: frozenset[str] = frozenset(
    {
        "ui",
        "link",
        "style",
        "box",
        "div",
        "label",
        "span",
        "button",
        "image",
        "progress",
        "input",
        "slider",
        "scroll",
    }
)


class UIParseError(ValueError):
    """Raised when a `.dui` file contains invalid XML or unsupported root structure."""

    def __init__(
        self,
        message: str,
        *,
        file: str = "",
        line: int | None = None,
        col: int | None = None,
    ) -> None:
        self.file = file
        self.line = line
        self.col = col
        self.raw_message = message
        loc = ""
        if file:
            loc += file
        if line is not None:
            loc += f":{line}"
            if col is not None:
                loc += f":{col}"
        full = f"{loc}: {message}" if loc else message
        super().__init__(full)

    def to_ipc_error(self) -> dict[str, object]:
        return {
            "file": self.file,
            "line": self.line,
            "col": self.col,
            "message": self.raw_message,
        }


_WS_RE = re.compile(r"\s+")


def _clean_text(raw: str | None) -> str:
    if not raw:
        return ""
    stripped = raw.strip()
    if not stripped:
        return ""
    # Collapse XML indentation newlines while preserving single spaces between words
    return _WS_RE.sub(" ", stripped)


def _extract_element_text(xml_el: ET.Element) -> str:
    """Extract text content of leaf-like elements (`<label>`, `<button>`, etc.)."""
    parts: list[str] = []
    if xml_el.text:
        t = _clean_text(xml_el.text)
        if t:
            parts.append(t)
    for child in xml_el:
        if child.tail:
            t = _clean_text(child.tail)
            if t:
                parts.append(t)
    return " ".join(parts)


def _build_element(
    xml_el: ET.Element,
    *,
    stylesheets: list[StyleSheet],
    linked_paths: list[Path],
    extra_bases: list[Path],
    file_label: str,
) -> UIElement | None:
    raw_tag = xml_el.tag
    # Strip optional XML namespace `{ns}tag`
    if "}" in raw_tag:
        raw_tag = raw_tag.split("}", 1)[1]
    tag_low = raw_tag.strip().lower()

    if tag_low == "link":
        rel = xml_el.attrib.get("rel", "stylesheet").strip().lower()
        href = xml_el.attrib.get("href", "").strip()
        if rel == "stylesheet" and href:
            resolved = resolve_resource_path(href, extra_bases=extra_bases)
            if not resolved.is_file():
                raise UIParseError(
                    f"Linked stylesheet not found: {href!r} (searched {resolved})",
                    file=file_label,
                )
            css_text = resolved.read_text(encoding="utf-8")
            stylesheets.append(parse_stylesheet(css_text, source_path=str(resolved)))
            linked_paths.append(resolved.resolve())
        return None

    if tag_low == "style":
        css_text = xml_el.text or ""
        if css_text.strip():
            stylesheets.append(parse_stylesheet(css_text, source_path=file_label))
        return None

    ctag = canonical_tag(tag_low)
    attrs = {k: str(v) for k, v in xml_el.attrib.items()}
    el_id = attrs.get("id", "").strip()
    class_attr = attrs.get("class", "")
    classes = [c for c in class_attr.split() if c]
    inline_style = attrs.get("style", "")

    # Only leaf/text-bearing nodes extract direct text (containers ignore indentation whitespace)
    text_content = ""
    if ctag in ("label", "button") or (len(xml_el) == 0 and xml_el.text and xml_el.text.strip()):
        text_content = _extract_element_text(xml_el)

    ui_el = UIElement(
        tag=ctag,
        id=el_id,
        classes=classes,
        attrs=attrs,
        text=text_content,
        inline_style=inline_style,
    )

    for child_xml in xml_el:
        child_node = _build_element(
            child_xml,
            stylesheets=stylesheets,
            linked_paths=linked_paths,
            extra_bases=extra_bases,
            file_label=file_label,
        )
        if child_node is not None:
            ui_el.append_child(child_node)

    return ui_el


def parse_dui_string(
    source: str,
    *,
    doc_id: str = "doc_1",
    doc_path: str | Path = "",
    base_dirs: Iterable[str | Path] = (),
    z: int = -500,
    owner_pid: int | None = None,
    visible: bool = True,
    coordinate_space: str = "logical",
) -> UIDocument:
    """Parse a `.dui` XML string into a `UIDocument` with resolved linked `.dcss` stylesheets."""
    file_label = str(doc_path) if doc_path else "<string>"
    try:
        xml_root = ET.fromstring(source)
    except ET.ParseError as exc:
        line, col = exc.position if hasattr(exc, "position") and exc.position else (None, None)
        # ET column is 0-based; expose 1-based column for editors/diagnostics
        col_1 = (col + 1) if isinstance(col, int) else None
        raise UIParseError(str(exc), file=file_label, line=line, col=col_1) from None

    root_tag = xml_root.tag.split("}", 1)[-1].strip().lower()
    if root_tag != "ui":
        raise UIParseError(
            f"Root element of a .dui document must be <ui>, got <{root_tag}>",
            file=file_label,
            line=1,
            col=1,
        )

    extra_bases: list[Path] = []
    if doc_path:
        p = Path(doc_path)
        if p.parent:
            extra_bases.append(p.parent)
    for bd in base_dirs:
        extra_bases.append(Path(bd))

    stylesheets: list[StyleSheet] = []
    linked_paths: list[Path] = []
    root_el = _build_element(
        xml_root,
        stylesheets=stylesheets,
        linked_paths=linked_paths,
        extra_bases=extra_bases,
        file_label=file_label,
    )
    assert root_el is not None

    return UIDocument(
        root=root_el,
        doc_id=doc_id,
        path=str(doc_path),
        stylesheets=stylesheets,
        linked_stylesheet_paths=linked_paths,
        z=z,
        owner_pid=owner_pid,
        visible=visible,
        coordinate_space=coordinate_space,
    )


def parse_dui_file(
    path: str | Path,
    *,
    doc_id: str = "doc_1",
    z: int = -500,
    owner_pid: int | None = None,
    visible: bool = True,
    coordinate_space: str = "logical",
) -> UIDocument:
    """Resolve and parse a `.dui` file from disk or frozen bundle (`resolve_resource_path`)."""
    resolved = resolve_resource_path(path)
    if not resolved.is_file():
        raise FileNotFoundError(f"UI document not found: {path!r} (resolved: {resolved})")

    content = resolved.read_text(encoding="utf-8")
    doc = parse_dui_string(
        content,
        doc_id=doc_id,
        doc_path=resolved,
        base_dirs=[resolved.parent],
        z=z,
        owner_pid=owner_pid,
        visible=visible,
        coordinate_space=coordinate_space,
    )
    # Keep original requested path if relative for cleaner logs, while storing resolved `source_path`
    doc.source_path = resolved.resolve()
    doc.path = str(path)
    return doc
