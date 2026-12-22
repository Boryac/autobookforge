"""Find new literal CSS hiding clauses that match authored spine text, not render pixels."""
from hashlib import sha256
from io import BytesIO
import re
from zipfile import ZipFile

from autobookforge.api.artifact_spine import visit_epub_documents
from check_epub_stylesheet_links import HTML, local_path
from prove_epub_chapter_browser import CSS_LITERAL_OR_COMMENT

MAX_ATTEMPTS = 400_000
MAX_WITNESSES = 4096
_COMPONENT = re.compile(r"(?:[a-z][a-z0-9-]*|\*)?(?:[.#][a-z_][a-z0-9_-]*)*", re.I | re.ASCII)
_NAME = re.compile(r"[a-z][a-z0-9-]*|\*", re.I | re.ASCII)
_ZERO = re.compile(r"[+-]?(?:0+(?:\.0*)?|\.0+)(?:[eE][+-]?[0-9]+)?%?\Z")
_SCOPE = re.compile(r"@(?:media|supports|container|layer)\b", re.I)


_VISIBLE = {
    "display": {"block", "inline", "inline-block", "contents", "table", "table-row",
                "table-cell", "list-item", "grid", "inline-grid", "flex", "inline-flex", "flow-root"},
    "visibility": {"visible"},
    "content-visibility": {"visible", "auto"},
    "opacity": {"1", "1.0", "100%"},
}


def _update(winners, text):
    prop, sep, value = text.partition(":")
    prop = prop.strip().lower()
    if not sep or prop not in _VISIBLE:
        return
    value, priority = re.subn(r"\s*!\s*important\s*\Z", "", value.strip(), flags=re.I)
    value = value.lower()
    hides = ((prop == "display" and value == "none")
             or (prop == "visibility" and value in {"hidden", "collapse"})
             or (prop == "content-visibility" and value == "hidden")
             or (prop == "opacity" and bool(_ZERO.fullmatch(value))))
    if not hides and value not in _VISIBLE[prop]:
        # An invalid or unrecognized value cannot negate a witnessed hide.
        return
    if priority or not winners.get(prop, (False, 0))[1]:
        winners[prop] = (hides, priority)


def _inline_hides(text):
    winners = {}
    for clause in _skeleton(text).split(";"):
        _update(winners, clause)
    return [prop for prop, (hides, _) in winners.items() if hides]


def _skeleton(text):
    return CSS_LITERAL_OR_COMMENT.sub(lambda token: " " * len(token[0]), text)


def _chain(selector):
    if len(selector) > 160:
        return None
    position, incoming, parts = 0, None, []
    while position < len(selector):
        token = _COMPONENT.match(selector, position)
        if token is None or not token[0] or len(parts) >= 8:
            return None
        term = token[0]
        name = _NAME.match(term)
        parts.append((incoming, name[0].lower() if name else "*",
                      re.findall(r"[.]([a-z_][a-z0-9_-]*)", term, re.I | re.ASCII),
                      re.findall(r"#([a-z_][a-z0-9_-]*)", term, re.I | re.ASCII)))
        end = token.end()
        if end == len(selector):
            return tuple(parts)
        position = end
        while position < len(selector) and selector[position].isspace():
            position += 1
        if position < len(selector) and selector[position] == ">":
            incoming = "child"
            position += 1
            while position < len(selector) and selector[position].isspace():
                position += 1
        elif position > end:
            incoming = "descendant"
        else:
            return None
    return None


def _rules(text):
    # Strings/comments are opaque, and only declarations inside a supported
    # grouping-rule chain and a statically matchable selector are recognized.
    skeleton = _skeleton(text)
    stack, start, output = [], 0, []
    for pos, char in enumerate(skeleton):
        if char not in "{;}":
            continue
        clause = skeleton[start:pos].strip()
        start = pos + 1
        if char == "{":
            if len(stack) >= 64:
                raise ValueError("CSS text-visibility nesting budget")
            stack.append((clause, {}))
            continue
        if not stack:
            continue
        selector, winners = stack[-1]
        _update(winners, clause)
        if char != "}":
            continue
        stack.pop()
        if not all(_SCOPE.match(item) for item, _ in stack):
            continue
        context = tuple(" ".join(item.split()) for item, _ in stack)
        for prop, (hides, _) in winners.items():
            if not hides:
                continue
            for branch in selector.split(","):
                chain = _chain(branch.strip())
                if chain is not None:
                    output.append((chain, prop, context))
                    if len(output) > 128:
                        raise ValueError("CSS text-visibility rule budget")
    return output


def _content_spans(root):
    body = root.find(HTML + "body")
    parents, spans, offset = {}, {}, 0

    def walk(node, suppressed):
        nonlocal offset
        if node.tag == HTML + "style":
            return False
        start = offset
        text = node.text or ""
        offset += len(text)
        has_text = bool(text.strip())
        suppressed = suppressed or "hidden" in node.attrib
        for child in node:
            parents[child] = node
            child_text = walk(child, suppressed)
            tail = child.tail or ""
            offset += len(tail)
            has_text |= child_text or bool(tail.strip())
        if has_text and not suppressed:
            spans[node] = (start, offset)
            return True
        return False

    if body is not None:
        parents[body] = root
        if walk(body, "hidden" in root.attrib):
            spans[root] = spans[body]
    return parents, spans


def visibility_witnesses(artifact):
    results, cache, ordinal, attempts, remaining = set(), {}, 0, MAX_ATTEMPTS, 8 * 1024 * 1024
    with ZipFile(BytesIO(artifact)) as archive:
        def read_rules(member):
            nonlocal remaining
            if member not in cache:
                try:
                    info = archive.getinfo(member)
                except KeyError as exc:
                    raise ValueError("linked CSS is unavailable for text-visibility review") from exc
                limit = min(remaining, 1024 * 1024)
                if info.file_size > limit:
                    raise ValueError("CSS text-visibility byte budget")
                with archive.open(info) as stream:
                    raw = stream.read(limit + 1)
                if len(raw) > limit:
                    raise ValueError("CSS text-visibility byte budget")
                remaining -= len(raw)
                cache[member] = _rules(raw.decode("utf-8-sig"))
            return cache[member]

        def visit(member, doc):
            nonlocal ordinal, attempts
            if member is None:
                return
            ordinal += 1
            linked = []
            for tag in doc.iter():
                media = tag.get("media", "").strip()
                constraint = ("media:" + " ".join(media.split()),) if media else ()
                if tag.tag == HTML + "style":
                    sources = _rules(tag.text or "")
                elif (tag.tag == HTML + "link" and tag.get("rel", "").lower().split() == ["stylesheet"]
                      and "disabled" not in tag.attrib and tag.get("href")):
                    path = local_path(member, tag.get("href"))
                    sources = read_rules(path) if path else ()
                else:
                    continue
                if len(linked) + len(sources) > 512:
                    raise ValueError("document CSS text-visibility rule budget")
                linked.extend((selector, prop, constraint + context) for selector, prop, context in sources)
            inline = [(node, prop) for node in doc.iter() if node.get("style")
                      for prop in _inline_hides(node.get("style"))]
            if not linked and not inline:
                return
            parents, spans = _content_spans(doc)

            def matches(node, chain, index):
                nonlocal attempts
                attempts -= 1
                if attempts < 0:
                    raise ValueError("CSS text-visibility match budget")
                incoming, tag, classes, ids = chain[index]
                if (not node.tag.startswith(HTML) or (tag != "*" and node.tag != HTML + tag)
                        or any(name not in node.get("class", "").split() for name in classes)
                        or any(name != node.get("id") for name in ids)):
                    return False
                if index == 0:
                    return True
                parent = parents.get(node)
                while parent is not None:
                    if matches(parent, chain, index - 1):
                        return True
                    if incoming == "child":
                        break
                    parent = parents.get(parent)
                return False

            def record(node, prop, context):
                results.add((ordinal, *spans[node], prop, context))
                if len(results) > MAX_WITNESSES:
                    raise ValueError("CSS text-visibility witness budget")

            for node, prop in inline:
                if node in spans:
                    record(node, prop, ())
            for selector, prop, context in linked:
                for node in spans:
                    if matches(node, selector, len(selector) - 1):
                        record(node, prop, context)

        visit_epub_documents(artifact, sha256(artifact).hexdigest(), visit)
    return results


def new_text_concealment(baseline, candidate):
    proposed = visibility_witnesses(candidate)
    return bool(proposed and proposed - visibility_witnesses(baseline))
