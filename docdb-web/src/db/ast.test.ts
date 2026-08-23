import { describe, expect, it } from "vitest";
import {
  isTextInline,
  isInlineMathInline,
  isRefInline,
  isBoldInline,
  isInlineNode,
  isHeadingBlock,
  isParagraphBlock,
  isBlockMathBlock,
  isCodeBlock,
  isFuncArg,
  isFuncCallBlock,
  isTableCell,
  isTableRow,
  isTableBlock,
  isListItem,
  isListBlock,
  isBlockNode,
} from "./ast";

describe("Inline Node Validators", () => {
  describe("isTextInline", () => {
    it("returns true for valid TextInline objects", () => {
      expect(isTextInline({ type: "text", value: "Hello world" })).toBe(true);
      expect(isTextInline({ type: "text", value: "" })).toBe(true);
    });

    it("returns false for invalid structures or primitives", () => {
      expect(isTextInline(null)).toBe(false);
      expect(isTextInline(undefined)).toBe(false);
      expect(isTextInline("text")).toBe(false);
      expect(isTextInline({ type: "text", value: 123 })).toBe(false);
      expect(isTextInline({ type: "other", value: "Hello" })).toBe(false);
    });
  });

  describe("isInlineMathInline", () => {
    it("returns true for valid InlineMathInline objects", () => {
      expect(isInlineMathInline({ type: "inline_math", content: "x^2 + y^2 = z^2" })).toBe(true);
    });

    it("returns false for invalid objects", () => {
      expect(isInlineMathInline({ type: "inline_math", content: 42 })).toBe(false);
      expect(isInlineMathInline({ type: "math", content: "x" })).toBe(false);
    });
  });

  describe("isRefInline", () => {
    it("returns true for valid RefInline objects", () => {
      expect(
        isRefInline({
          type: "ref",
          label: "fig-1",
          resolved: "Figure 1",
        })
      ).toBe(true);
    });

    it("returns false when missing required properties or types are wrong", () => {
      expect(isRefInline({ type: "ref", label: "fig-1" })).toBe(false);
      expect(isRefInline({ type: "ref", label: "fig-1", resolved: 123 })).toBe(false);
    });
  });

  describe("isBoldInline", () => {
    it("returns true for valid BoldInline with empty or valid inline children", () => {
      expect(isBoldInline({ type: "bold", body: [] })).toBe(true);
      expect(
        isBoldInline({
          type: "bold",
          body: [
            { type: "text", value: "Bold text" },
            { type: "inline_math", content: "a = b" },
          ],
        })
      ).toBe(true);
    });

    it("returns false if body contains invalid nodes or non-array", () => {
      expect(isBoldInline({ type: "bold", body: "not an array" })).toBe(false);
      expect(
        isBoldInline({
          type: "bold",
          body: [{ type: "unknown" }],
        })
      ).toBe(false);
    });
  });

  describe("isInlineNode", () => {
    it("correctly identifies all inline variants", () => {
      expect(isInlineNode({ type: "text", value: "a" })).toBe(true);
      expect(isInlineNode({ type: "inline_math", content: "b" })).toBe(true);
      expect(isInlineNode({ type: "ref", label: "l", resolved: "r" })).toBe(true);
      expect(isInlineNode({ type: "bold", body: [] })).toBe(true);
    });

    it("returns false for non-inline objects", () => {
      expect(isInlineNode({ type: "paragraph", body: [] })).toBe(false);
      expect(isInlineNode(null)).toBe(false);
    });
  });
});

describe("Block Sub-structure Validators", () => {
  describe("isFuncArg", () => {
    it("returns true for valid FuncArg objects", () => {
      expect(
        isFuncArg({
          key: "width",
          kind: "string",
          value: { Str: "100px" },
        })
      ).toBe(true);
    });

    it("returns false for invalid inputs", () => {
      expect(isFuncArg({ key: "width", kind: "string", value: null })).toBe(false);
      expect(isFuncArg({ key: 123, kind: "string", value: {} })).toBe(false);
    });
  });

  describe("isTableCell & isTableRow & isListItem", () => {
    it("validates TableCell correctly", () => {
      expect(
        isTableCell({
          blocks: [{ type: "paragraph", body: [{ type: "text", value: "Cell text" }] }],
        })
      ).toBe(true);
      expect(isTableCell({ blocks: "invalid" })).toBe(false);
    });

    it("validates TableRow correctly", () => {
      expect(
        isTableRow({
          cells: [{ blocks: [] }],
        })
      ).toBe(true);
      expect(isTableRow({ cells: [{ blocks: ["invalid"] }] })).toBe(false);
    });

    it("validates ListItem correctly", () => {
      expect(isListItem({ blocks: [] })).toBe(true);
      expect(isListItem({ blocks: null })).toBe(false);
    });
  });
});

describe("Block Node Validators", () => {
  describe("isHeadingBlock", () => {
    it("validates valid HeadingBlock with or without optional fields", () => {
      expect(
        isHeadingBlock({
          type: "heading",
          level: 1,
          body: [{ type: "text", value: "Title" }],
        })
      ).toBe(true);

      expect(
        isHeadingBlock({
          type: "heading",
          level: 2,
          id: "sec-1",
          label: "Section 1",
          body: [],
        })
      ).toBe(true);
    });

    it("rejects invalid heading blocks", () => {
      expect(isHeadingBlock({ type: "heading", level: "1", body: [] })).toBe(false);
      expect(isHeadingBlock({ type: "heading", level: 1, id: 123, body: [] })).toBe(false);
    });
  });

  describe("isParagraphBlock", () => {
    it("validates ParagraphBlock structure", () => {
      expect(
        isParagraphBlock({
          type: "paragraph",
          body: [{ type: "text", value: "Paragraph content" }],
        })
      ).toBe(true);
    });

    it("rejects non-paragraph objects", () => {
      expect(isParagraphBlock({ type: "paragraph", body: "invalid" })).toBe(false);
    });
  });

  describe("isBlockMathBlock", () => {
    it("validates BlockMathBlock with mandatory and optional fields", () => {
      expect(isBlockMathBlock({ type: "block_math", content: "E = mc^2" })).toBe(true);
      expect(
        isBlockMathBlock({
          type: "block_math",
          content: "a^2 + b^2 = c^2",
          id: "eq-1",
          label: "Pythagoras",
        })
      ).toBe(true);
    });

    it("fails when content is missing or wrongly typed", () => {
      expect(isBlockMathBlock({ type: "block_math" })).toBe(false);
      expect(isBlockMathBlock({ type: "block_math", content: 123 })).toBe(false);
    });
  });

  describe("isCodeBlock", () => {
    it("validates CodeBlock structure", () => {
      expect(
        isCodeBlock({
          type: "code_block",
          language: "typescript",
          content: "const a = 1;",
        })
      ).toBe(true);
    });

    it("rejects invalid types", () => {
      expect(
        isCodeBlock({
          type: "code_block",
          language: "ts",
          content: 123,
        })
      ).toBe(false);
    });
  });

  describe("isFuncCallBlock", () => {
    it("validates FuncCallBlock with args and nested body blocks", () => {
      expect(
        isFuncCallBlock({
          type: "func_call",
          name: "callout",
          args: [{ key: "type", kind: "str", value: { Str: "info" } }],
          body: [{ type: "paragraph", body: [] }],
        })
      ).toBe(true);
    });

    it("rejects invalid FuncCallBlock structures", () => {
      expect(
        isFuncCallBlock({
          type: "func_call",
          name: "callout",
          args: "invalid_args",
          body: [],
        })
      ).toBe(false);
    });
  });

  describe("isTableBlock", () => {
    it("validates complete TableBlock structures including nullable optional fields", () => {
      expect(
        isTableBlock({
          type: "table",
          columns: 2,
          header_rows: 1,
          id: null,
          label: null,
          rows: [
            {
              cells: [
                { blocks: [{ type: "paragraph", body: [] }] },
                { blocks: [] },
              ],
            },
          ],
        })
      ).toBe(true);
    });

    it("rejects tables with invalid header row / column counts or invalid row types", () => {
      expect(
        isTableBlock({
          type: "table",
          columns: "2",
          header_rows: 1,
          rows: [],
        })
      ).toBe(false);
    });
  });

  describe("isListBlock", () => {
    it("validates ListBlock structures", () => {
      expect(
        isListBlock({
          type: "list",
          ordered: true,
          items: [{ blocks: [{ type: "paragraph", body: [] }] }],
        })
      ).toBe(true);
    });

    it("rejects invalid ListBlock structures", () => {
      expect(
        isListBlock({
          type: "list",
          ordered: "true",
          items: [],
        })
      ).toBe(false);
    });
  });

  describe("isBlockNode", () => {
    it("identifies all valid block node types", () => {
      expect(isBlockNode({ type: "heading", level: 1, body: [] })).toBe(true);
      expect(isBlockNode({ type: "paragraph", body: [] })).toBe(true);
      expect(isBlockNode({ type: "block_math", content: "x" })).toBe(true);
      expect(isBlockNode({ type: "code_block", language: "js", content: "" })).toBe(true);
      expect(isBlockNode({ type: "func_call", name: "test", args: [], body: [] })).toBe(true);
      expect(isBlockNode({ type: "table", columns: 1, header_rows: 0, rows: [] })).toBe(true);
      expect(isBlockNode({ type: "list", ordered: false, items: [] })).toBe(true);
    });

    it("returns false for invalid or unknown block node types", () => {
      expect(isBlockNode({ type: "unknown_block" })).toBe(false);
      expect(isBlockNode({ type: "text", value: "inline node" })).toBe(false);
      expect(isBlockNode(null)).toBe(false);
      expect(isBlockNode(42)).toBe(false);
    });
  });
});