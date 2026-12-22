"""Pure plan, build, and verification of a public-only EPUB sample, without publishing."""
from hashlib import sha256
from html import escape
import json
from io import BytesIO
import re
from xml.etree import ElementTree as ET
from zipfile import BadZipFile

from ebooklib import epub

from .artifact_channel import _first_stored_mimetype
from .artifact_spine import ArtifactSpineError, _open_epub_package, inspect_epub_spine, read_epub_package_metadata
from .artifact_review_excerpt import _one_document, _select_text
from ..core.authored_external_link import validate_public_url

_INPUT_SCHEMA = "autobookforge.epub-public-sample.v1"
_SCHEMA = "autobookforge.epub-public-sample-plan.v1"
_DC = "{http://purl.org/dc/elements/1.1/}"
_OPF = "{http://www.idpf.org/2007/opf}"
_HTML = "{http://www.w3.org/1999/xhtml}"
_SAMPLE_CSS_PATH = "styles/sample.css"
_SAMPLE_CSS = b"""
body { margin: 1.5em auto; padding-inline: .8em; max-width: 36em; line-height: 1.75; overflow-wrap: anywhere; }
h1 { margin-block: .5em 1.25em; line-height: 1.35; }
p { margin-block: .8em; }
.abf-public-sample-label { display: inline-block; font-size: .85em; line-height: 1.4;
    border-block-end: 1px solid currentColor; margin-block: .2em 1.1em; padding-block-end: .3em; }
a { text-decoration: underline; }
a:focus { outline: 2px solid currentColor; outline-offset: .15em; }
"""



_TAGS = frozenset("""
en en-US en-GB en-AU en-CA zh zh-Hans zh-Hant zh-CN zh-TW zh-HK ja ja-JP ko ko-KR
fr fr-FR fr-CA de de-DE es es-ES es-MX it it-IT pt pt-PT pt-BR ar ru hi th vi id nl pl tr uk
""".split())


_FORBIDDEN_CHARS = frozenset("\u202a\u202b\u202c\u202d\u202e\u2066\u2067\u2068\u2069")


def _literal(value, maximum):
    return (isinstance(value,str) and 0 < len(value) <= maximum and value.strip() == value
            and not any(ord(ch) < 32 or 127 <= ord(ch) <= 159 or ch in _FORBIDDEN_CHARS for ch in value))


def _require(condition,message):
    if not condition:
        raise ValueError(message)


def _canonical(data):
    return json.dumps(data,ensure_ascii=False,sort_keys=True,separators=(",",":")).encode("utf-8")


def validate_public_sample_info(data) -> dict:
    keys={"schema","title","author","language","notice"}
    _require(isinstance(data,dict) and keys <= data.keys() <= keys|{"cta","presentation"}
             and data["schema"]==_INPUT_SCHEMA and _literal(data["title"],160)
             and _literal(data["author"],160) and _literal(data["notice"],400)
             and isinstance(data["language"],str) and data["language"] in _TAGS,
             "Use explicit bounded public sample metadata and a supported language.")
    if "cta" in data:
        link=data["cta"]
        _require(isinstance(link,dict) and link.keys()=={"label","url"} and _literal(link["label"],160),
                 "Use one authored public CTA label and HTTPS URL.")
        validate_public_url(link["url"])
        _require(link["label"] != link["url"],"Use a distinct link label.")
    if "presentation" in data:
        presentation=data["presentation"]
        _require(isinstance(presentation,dict) and presentation.keys()=={"style","sample_label"}
                 and presentation["style"]=="editorial" and _literal(presentation["sample_label"],64),
                 "Use the explicit editorial presentation and a short authored sample label.")
    return data


def plan_public_sample(digest, payload_size, rows, info, selected):
    # New artifact identity is derived only from deliberately public fields and
    # exact public paragraphs, not the source edition or its private identifiers.
    identifier="urn:sha256:"+sha256(_canonical({"public":info,"public_chapters":[
        {"title":row["title"],"paragraphs":row["paragraphs"]} for row in rows
    ]})).hexdigest()
    plan={"schema":_SCHEMA,"source_sha256":digest,"source_bytes":payload_size,"selection":selected,
          "public":info,"public_sample_identifier":identifier}
    return dict(plan,accept=sha256(_canonical(plan)).hexdigest())


def build_public_sample(target,plan,rows):
    public=plan["public"]
    language=public["language"]
    book=epub.EpubBook()
    book.set_identifier(plan["public_sample_identifier"])
    book.set_title(public["title"])
    book.set_language(language)
    book.add_author(public["author"])
    notice=epub.EpubHtml(uid="sample-notice",title=public["title"],file_name="notice.xhtml",lang=language)
    notice.content=("<h1>"+escape(public["title"])+"</h1><p>"+escape(public["author"])
                    +"</p><p>"+escape(public["notice"])+"</p>")
    presentation=public.get("presentation")
    if presentation:
        label='<p class="abf-public-sample-label">'+escape(presentation["sample_label"])+'</p>'
        notice.content=("<h1>"+escape(public["title"])+"</h1>"+label+"<p>"+escape(public["author"])
                        +"</p><p>"+escape(public["notice"])+"</p>")
        css=epub.EpubItem(uid="sample-editorial-css",file_name=_SAMPLE_CSS_PATH,media_type="text/css",content=_SAMPLE_CSS)
        book.add_item(css)
        notice.add_item(css)
    items=[notice]
    for i,row in enumerate(rows,1):
        doc=epub.EpubHtml(uid=f"sample-{i:02d}",title=row["title"],file_name=f"sample-{i:02d}.xhtml",lang=language)
        html="<h1>"+escape(row["title"])+"</h1>"+"".join("<p>"+escape(line)+"</p>" for line in row["paragraphs"])
        if i==len(rows) and "cta" in public:
            link=public["cta"]
            html+='<p><a href="'+escape(link["url"],quote=True)+'">'+escape(link["label"])+'</a></p>'
        if presentation:
            html="<h1>"+escape(row["title"])+"</h1>"+label+"".join("<p>"+escape(line)+"</p>" for line in row["paragraphs"])
            if i==len(rows) and "cta" in public:
                link=public["cta"]
                html+='<p><a href="'+escape(link["url"],quote=True)+'">'+escape(link["label"])+'</a></p>'
            doc.add_item(css)
        doc.content=html
        items.append(doc)
    for item in items:
        book.add_item(item)
    book.add_item(epub.EpubNcx())
    book.add_item(epub.EpubNav())
    book.toc=tuple(items)
    book.spine=["nav",*items]
    epub.write_epub(target,book,{"raise_exceptions":True})


def _document(archive,name,expected_title,paragraphs,link=None,presentation=None):
    page=ET.fromstring(archive.read(name))
    _require(page.findtext(_HTML+"head/"+_HTML+"title")==expected_title,"Unexpected generated document title.")
    body=page.find(_HTML+"body")
    children=list(body)
    _require(len(children)==1+len(paragraphs)+(1 if link else 0)+(1 if presentation else 0)
             and children[0].tag==_HTML+"h1" and children[0].text==expected_title and not len(children[0]),
             "Generated document structure changed.")
    styles=page.findall(_HTML+"head/"+_HTML+"link")
    start=1
    if presentation:
        marker=children[1]
        _require(marker.tag==_HTML+"p" and marker.attrib=={"class":"abf-public-sample-label"}
                 and marker.text==presentation["sample_label"] and not len(marker),"Generated sample label differs.")
        _require(len(styles)==1 and styles[0].get("href")==_SAMPLE_CSS_PATH
                 and styles[0].get("rel")=="stylesheet" and styles[0].get("type")=="text/css",
                 "Generated public style link differs.")
        start=2
    else:
        _require(not styles,"Unexpected style resource.")
    for node,line in zip(children[start:start+len(paragraphs)],paragraphs):
        _require(node.tag==_HTML+"p" and node.text==line and not len(node) and not node.attrib,
                 "Generated public paragraph changed.")
    if link:
        last=children[-1]
        _require(last.tag==_HTML+"p" and len(last)==1 and last[0].tag==_HTML+"a"
                 and last[0].attrib=={"href":link["url"]} and last[0].text==link["label"]
                 and not len(last[0]),"Unexpected CTA content.")
    _require(not any(node.get("src") for node in page.iter()),"Unexpected bundled image or resource.")
    _require(len(list(page.iter(_HTML+"a")))==(1 if link else 0),"Unexpected link.")


def verify_public_sample(payload,plan,rows):
    public=plan["public"]
    _require(0 < len(payload) <= 1024 * 1024,"Generated sample exceeds its bounded size.")
    digest=sha256(payload).hexdigest()
    _require(_first_stored_mimetype(payload),"Invalid generated EPUB MIME header.")
    index=inspect_epub_spine(payload,digest)
    meta=read_epub_package_metadata(payload,digest)
    for key,expected in (("title",public["title"]),("creator",public["author"]),("language",public["language"]),
                         ("identifier",plan["public_sample_identifier"])):
        _require([record.text for record in meta.findall(_DC+key)]==[expected],"Unexpected public EPUB metadata.")
    _require(all(record.tag in {_DC+"title",_DC+"creator",_DC+"language",_DC+"identifier",_OPF+"meta"}
                 for record in meta),"Undeclared EPUB metadata.")
    with _open_epub_package(payload,digest) as (archive,members,package_path,package):
        folder=package_path.rpartition("/")[0]
        prefix=folder+"/" if folder else ""
        chapters=[f"sample-{i:02d}.xhtml" for i in range(1,len(rows)+1)]
        names=["nav.xhtml","notice.xhtml",*chapters]
        expected_members={"mimetype","META-INF/container.xml",package_path,
                          *(prefix+name for name in ("toc.ncx",*names))}
        presentation=public.get("presentation")
        if presentation:
            expected_members.add(prefix+_SAMPLE_CSS_PATH)
            _require(archive.read(prefix+_SAMPLE_CSS_PATH)==_SAMPLE_CSS,
                     "Generated public style bytes changed.")
        _require(set(members)==expected_members and len(index["spine"])==len(names),
                 "Unexpected extra EPUB archive members.")
        by_id={item.get("id"):item.get("href") for item in package.findall(_OPF+"manifest/"+_OPF+"item")}
        spine=[by_id.get(ref.get("idref")) for ref in package.findall(_OPF+"spine/"+_OPF+"itemref")]
        _require(spine==names,"Generated reading order changed.")
        nav=ET.fromstring(archive.read(prefix+"nav.xhtml"))
        _require([node.get("href") for node in nav.iter(_HTML+"a")]==["notice.xhtml",*chapters],
                 "Unexpected generated navigation targets.")
        _document(archive,prefix+"notice.xhtml",public["title"],[public["author"],public["notice"]],presentation=presentation)
        for i,(chapter,row) in enumerate(zip(chapters,rows),1):
            link=public.get("cta") if i==len(rows) else None
            _document(archive,prefix+chapter,row["title"],row["paragraphs"],link,presentation=presentation)
    return {"output_sha256":digest,"output_bytes":len(payload)}



PUBLIC_SAMPLE_REQUEST_LIMIT = 12 * 1024
_DIGEST = re.compile("[a-f0-9]{64}")


def _distinct_pairs(pairs):
    record = {}
    for key, value in pairs:
        _require(key not in record, "Duplicate sample request field.")
        record[key] = value
    return record


def _valid_pin(value):
    return isinstance(value, str) and _DIGEST.fullmatch(value) is not None


def decode_public_sample_request(raw: bytes):
    _require(0 < len(raw) <= PUBLIC_SAMPLE_REQUEST_LIMIT, "Sample request is outside its byte limit.")
    data = json.loads(raw.decode("utf-8"), object_pairs_hook=_distinct_pairs)
    keys = {"sha256", "chapters", "public"}
    _require(isinstance(data, dict) and data.keys() in (keys, keys | {"accept", "consent"})
             and _valid_pin(data["sha256"]), "Expected an exact sample source and choices.")
    if "accept" in data:
        _require(data.get("consent") is True and _valid_pin(data["accept"]), "Explicit sample approval required.")
    chapters = data["chapters"]
    _require(isinstance(chapters, list) and 1 <= len(chapters) <= 3, "Select one through three readable chapters.")
    last = 0
    for chapter in chapters:
        _require(isinstance(chapter, dict) and chapter.keys() == {"ordinal", "title_sha256", "paragraph_sha256"}
                 and type(chapter["ordinal"]) is int and last < chapter["ordinal"] <= 256
                 and _valid_pin(chapter["title_sha256"]), "Invalid selected chapter.")
        pins = chapter["paragraph_sha256"]
        _require(isinstance(pins, list) and 1 <= len(pins) <= 8 and all(_valid_pin(pin) for pin in pins)
                 and len(set(pins)) == len(pins), "Invalid ordered sample paragraph selection.")
        last = chapter["ordinal"]
    _require(len(_canonical(data["public"])) <= 8192, "Public metadata exceeds its exact limit.")
    validate_public_sample_info(data["public"])
    return data


def process_public_sample(payload: bytes, digest: str, request: dict) -> dict:
    """Use only explicitly pinned ordinary paragraphs from an already verified snapshot."""
    if digest != request["sha256"]:
        raise ArtifactSpineError("Sample source does not match the exact request.")
    rows, evidence = [], []
    for chapter in request["chapters"]:
        ordinal = chapter["ordinal"]
        document, member_pin = _one_document(payload, digest, ordinal, with_pin=True)
        title = document.findtext(_HTML+"head/"+_HTML+"title","").strip()
        if not _literal(title, 160) or sha256(title.encode("utf-8")).hexdigest() != chapter["title_sha256"]:
            raise ArtifactSpineError("Sample title no longer matches.")
        paragraphs = []
        last = 0
        for pin in chapter["paragraph_sha256"]:
            literal, position = _select_text(document, pin)
            if position <= last or not _literal(literal, 4096):
                raise ArtifactSpineError("Sample paragraphs no longer match their order.")
            paragraphs.append(literal)
            last = position
        rows.append({"ordinal":ordinal,"title":title,"paragraphs":paragraphs})
        evidence.append({"ordinal":ordinal,"title":title,"chapter_member_sha256":member_pin,
                         "paragraph_sha256":chapter["paragraph_sha256"]})
    plan = plan_public_sample(digest, len(payload), rows, request["public"], evidence)
    receipt = {"schema":"autobookforge.epub-public-sample-web.v1", "source_sha256":digest, "source_bytes":len(payload),
               "accept":plan["accept"], "chapters":len(rows), "paragraphs":sum(len(row["paragraphs"]) for row in rows),
               "publication_approved":False}
    if "accept" not in request:
        return dict(receipt,state="preview")
    if request["accept"] != plan["accept"]:
        raise ArtifactSpineError("Sample approval is stale.")
    try:
        with BytesIO() as target:
            build_public_sample(target,plan,rows)
            content = target.getvalue()
        proof = verify_public_sample(content,plan,rows)
    except (ValueError, OSError, RuntimeError, ET.ParseError, BadZipFile):
        raise ArtifactSpineError("Generated public sample failed exact verification.") from None
    return dict(receipt,state="built",payload=content,**proof)
