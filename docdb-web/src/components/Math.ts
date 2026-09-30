
import { type BlockMathBlockT } from "../db/ast";
import { h } from "../framework";

// Mock/wrapper around renderMath
declare function renderMath(content: string, displayMode: boolean): string;

export function BlockMathView(block: BlockMathBlockT): HTMLElement {
  const container = h("div", { class: "block-math-wrapper" });

  // 1. Placeholder / Empty State
  if (!block.content || !block.content.trim()) {
    container.append(
      h("div", { class: "math-placeholder" }, [
        h("span", { class: "placeholder-text" }, ["\\[ Empty Math Block \\]"])
      ])
    );
    return container;
  }

  // 2. Render State with Error Fallback
  try {
    const mathHtml = renderMath(block.content, true);
    
    // Create element and inject rendered HTML safely
    const mathContentEl = h("div", { class: "math-rendered" });
    mathContentEl.innerHTML = mathHtml;
    
    container.append(mathContentEl);
  } catch (error) {
    // 3. Fallback state when renderMath fails
    container.append(
      h("div", { class: "math-error" }, [
        `Failed to render math: ${block.content}`
      ])
    );
  }

  return container;
}