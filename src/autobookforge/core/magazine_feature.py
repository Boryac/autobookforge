"""One expressly authored, reflowable magazine feature with a pinned photograph."""
from dataclasses import dataclass
import json
from pathlib import Path

from .chapter_figure import InlineFigureSpec, _load_figure, _prepare_figure_details, _read_local_file, _text
from .splitter import BookSplit

FEATURE_IMAGE_PATH = "images/magazine-feature.png"
FEATURE_CSS = """
.abf-magazine-feature { margin-block: 1.65em; overflow-wrap: anywhere; }
.abf-magazine-feature header { margin-block-end: 1.1em; border-block-start: thin solid currentColor; padding-block-start: .7em; }
.abf-magazine-feature header p { text-indent: 0; margin-block: .35em; }
.abf-magazine-feature .abf-feature-kicker { font-size: .875em; font-weight: bold; }
.abf-magazine-feature .abf-feature-headline { text-align: start; margin-block: .2em; }
.abf-magazine-feature .abf-feature-deck { font-weight: bold; }
.abf-magazine-feature .abf-feature-byline { font-size: .875em; }
.abf-magazine-feature .abf-chapter-figure { margin-inline: 0; }
.abf-magazine-feature .abf-chapter-figure > img { height: auto; object-fit: contain; }
.abf-feature-copy p { widows: 2; orphans: 2; }
@media (min-width: 44em) {
  .abf-feature-copy { column-count: 2; column-gap: 1.4em; column-rule: thin solid currentColor; }
  .abf-feature-copy p { break-inside: avoid; }
}
"""


@dataclass(frozen=True)
class MagazineFeature:
    kicker: str
    headline: str
    deck: str
    byline: str
    body: tuple[str, ...]
    figure: InlineFigureSpec


def load_magazine_feature(path: str | Path) -> MagazineFeature:
    path = Path(path)
    if path.suffix.lower() != ".json" or path.as_posix().startswith("//"):
        raise ValueError("Magazine feature requires local JSON.")

    def unique(pairs):
        fields = {}
        for key, value in pairs:
            if key in fields:
                raise ValueError("Duplicate magazine feature field.")
            fields[key] = value
        return fields

    try:
        data=json.loads(_read_local_file(path,16*1024).decode("utf-8"),object_pairs_hook=unique)
    except (UnicodeDecodeError,json.JSONDecodeError,RecursionError) as exc:
        raise ValueError("Invalid UTF-8 magazine feature manifest.") from exc
    if (not isinstance(data,dict) or data.keys()!={"chapter_index","kicker","headline","deck","byline","body","png","sha256","alt","caption"}
            or not isinstance(data["body"],list) or not 2<=len(data["body"])<=6):
        raise ValueError("Magazine feature needs four authored header lines, two to six paragraphs and a pinned PNG.")
    fields={key:data.pop(key) for key in ("kicker","headline","deck","byline","body")}
    fields["body"]=tuple(fields["body"])
    _text(fields["headline"],"feature headline")
    figure=_load_figure(path.parent,{**data,"after_paragraph":fields["headline"]},8*1024*1024)
    return MagazineFeature(**fields,figure=figure)


def _line(value: str, limit: int) -> str:
    if not isinstance(value,str) or len(value)>limit or value!=value.strip() or len(value.splitlines())!=1:
        raise ValueError("Magazine feature text must be an exact bounded authored line.")
    return _text(value,"magazine feature line")


def prepare_magazine_feature(book: BookSplit, spec: MagazineFeature) -> dict[int,str]:
    kicker=_line(spec.kicker,64)
    headline=_line(spec.headline,140)
    deck=_line(spec.deck,320)
    byline=_line(spec.byline,96)
    if (not isinstance(spec.body,tuple) or not 2<=len(spec.body)<=6 or not isinstance(spec.figure,InlineFigureSpec)
            or spec.figure.chapter_title is not None or spec.figure.after_paragraph!=spec.headline):
        raise ValueError("Magazine feature needs exact body paragraphs and an image attached to the selected headline.")
    body="".join(f"<p>{_line(paragraph,480)}</p>" for paragraph in spec.body)
    (headline_row,photo),_=_prepare_figure_details(book,spec.figure,FEATURE_IMAGE_PATH,16_000_000)
    chapter=next(ch for ch in book.chapters if ch.index==spec.figure.chapter_index)
    rows=[(i,line.strip()) for i,line in enumerate(chapter.content.split("\n")) if line.strip()]
    headline_at=next(i for i,(source_index,_) in enumerate(rows) if source_index==headline_row)
    expected=(spec.kicker,spec.headline,spec.deck,spec.byline,*spec.body)
    if headline_at==0 or [line for _,line in rows[headline_at-1:headline_at-1+len(expected)]]!=list(expected):
        raise ValueError("Magazine feature header and body must match one exact contiguous authored sequence.")
    selected=rows[headline_at-1:headline_at-1+len(expected)]
    html=(f'<article class="abf-magazine-feature" aria-labelledby="abf-magazine-headline">'
          f'<header><p class="abf-feature-kicker">{kicker}</p>'
          f'<h2 class="abf-feature-headline" id="abf-magazine-headline">{headline}</h2>'
          f'<p class="abf-feature-deck">{deck}</p><p class="abf-feature-byline">{byline}</p></header>'
          f'{photo}<div class="abf-feature-copy">{body}</div></article>')
    blocks=dict.fromkeys((i for i,_ in selected),"")
    blocks[selected[0][0]]=html
    return blocks
