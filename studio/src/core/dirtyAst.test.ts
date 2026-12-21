import { describe, expect, it, vi } from 'vitest'

import { sameAst } from '../state/store'

type Block = {
  kind: 'paragraph' | 'heading'
  text: string
  level?: number
}

type Chapter = {
  id: string
  title: string
  blocks: Block[]
  word_count: number
}

type BookAst = {
  title: string
  author?: string
  language?: string
  chapters: Chapter[]
  total_blocks: number
  word_count: number
  source_kind: string
  source_encoding?: string
  encoding_confidence?: number
}

function makeAst(): BookAst {
  return {
    title: '测试书稿',
    author: '佚名',
    language: 'zh-CN',
    chapters: [
      {
        id: 'ch-1',
        title: '第一章',
        blocks: [
          { kind: 'heading', text: '开端', level: 1 },
          { kind: 'paragraph', text: '第一段正文。' },
        ],
        word_count: 6,
      },
      {
        id: 'ch-2',
        title: '第二章',
        blocks: [
          { kind: 'heading', text: '转折', level: 1 },
          { kind: 'paragraph', text: '第二段正文。' },
        ],
        word_count: 6,
      },
    ],
    total_blocks: 4,
    word_count: 12,
    source_kind: 'markdown',
    source_encoding: 'utf-8',
    encoding_confidence: 1,
  }
}

describe('sameAst', () => {
  it('accepts the same reference and null on both sides', () => {
    const ast = makeAst()
    expect(sameAst(ast, ast)).toBe(true)
    expect(sameAst(null, null)).toBe(true)
  })

  it('accepts independent structurally equal copies', () => {
    const a = makeAst()
    const b = makeAst()
    expect(a).not.toBe(b)
    expect(sameAst(a, b)).toBe(true)
  })

  it('rejects a changed heading level', () => {
    const a = makeAst()
    const b = makeAst()
    b.chapters[0].blocks[0].level = 2
    expect(sameAst(a, b)).toBe(false)
  })

  it('rejects changed heading text', () => {
    const a = makeAst()
    const b = makeAst()
    b.chapters[1].blocks[0].text = '改写的标题'
    expect(sameAst(a, b)).toBe(false)
  })

  it('rejects metadata changes', () => {
    const edits: Array<[string, (ast: BookAst) => void]> = [
      ['title', (ast) => { ast.title = '另一本书' }],
      ['author', (ast) => { ast.author = '另一位作者' }],
      ['language', (ast) => { ast.language = 'en' }],
      ['total_blocks', (ast) => { ast.total_blocks = 5 }],
      ['word_count', (ast) => { ast.word_count = 13 }],
      ['source_kind', (ast) => { ast.source_kind = 'epub' }],
      ['source_encoding', (ast) => { ast.source_encoding = 'gbk' }],
      ['encoding_confidence', (ast) => { ast.encoding_confidence = 0.8 }],
    ]

    for (const [field, edit] of edits) {
      const a = makeAst()
      const b = makeAst()
      edit(b)
      expect(sameAst(a, b), field).toBe(false)
    }
  })

  it('rejects a changed chapter order', () => {
    const a = makeAst()
    const b = makeAst()
    b.chapters.reverse()
    expect(sameAst(a, b)).toBe(false)
  })

  it('compares equal after a simulated edit is reverted', () => {
    const original = makeAst()
    const edited = makeAst()

    edited.chapters[0].blocks[0].level = 3
    edited.chapters[0].blocks[1].text = '临时修改。'
    edited.word_count = 99
    expect(sameAst(original, edited)).toBe(false)

    edited.chapters[0].blocks[0].level = 1
    edited.chapters[0].blocks[1].text = '第一段正文。'
    edited.word_count = 12
    expect(sameAst(original, edited)).toBe(true)
  })

  it('does not invoke JSON.stringify while comparing', () => {
    const a = makeAst()
    const b = makeAst()

    const spy = vi.spyOn(JSON, 'stringify')
    let equal = false
    let stringifyCalls = -1
    try {
      equal = sameAst(a, b)
    } finally {
      stringifyCalls = spy.mock.calls.length
      spy.mockRestore()
    }

    expect(equal).toBe(true)
    expect(stringifyCalls).toBe(0)
  })
})
