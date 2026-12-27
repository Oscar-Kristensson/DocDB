import argparse
import random
from pathlib import Path

NOISE_WORDS = [
    "vektor",
    "avbildning",
    "matris",
    "rum",
    "bas",
    "linjär",
    "kombination",
    "projektion",
    "spegling",
    "egenvärde",
    "egenvektor",
    "kärna",
    "nollrum",
    "ortogonal",
    "rotation",
    "skjuvning",
    "töjning",
    "origo",
    "plan",
    "axel",
]

MATH_SYMBOLS = [
    r"\vec{x}",
    r"\vec{y}",
    r"\vec{u}",
    r"\vec{v}",
    r"\vec{a}",
    r"\vec{n}",
    r"\lambda",
    r"\theta",
    r"A",
    r"B",
    r"P",
    r"H",
    r"T",
    r"\mathbb{R}^n",
]


def rand_words(rng: random.Random, min_len: int = 4, max_len: int = 12) -> str:
    count = rng.randint(min_len, max_len)
    words = [rng.choice(NOISE_WORDS) for _ in range(count)]
    words[0] = words[0].capitalize()
    return " ".join(words)


def rand_inline_math(rng: random.Random) -> str:
    a, b = rng.sample(MATH_SYMBOLS, 2)
    op = rng.choice(["=", r"\neq", r"\in", r"\approx", r"\to"])
    return f"${a} {op} {b}$"


def rand_block_math(rng: random.Random) -> str:
    a11, a12 = rng.randint(-4, 4), rng.randint(-4, 4)
    a21, a22 = rng.randint(-4, 4), rng.randint(-4, 4)
    x1, x2 = rng.choice(["x_1", "u_1", "v_1"]), rng.choice(["x_2", "u_2", "v_2"])
    return (
        "$$\n"
        f"\\begin{{bmatrix}} {a11} && {a12} \\\\ {a21} && {a22} \\end{{bmatrix}}"
        f"\\begin{{bmatrix}} {x1} \\\\ {x2} \\end{{bmatrix}} = "
        f"\\begin{{bmatrix}} {a11}{x1} + ({a12}){x2} \\\\ {a21}{x1} + ({a22}){x2} \\end{{bmatrix}}\n"
        "$$"
    )


def rand_text_paragraph(rng: random.Random) -> str:
    parts = [rand_words(rng, 4, 9)]
    if rng.random() < 0.7:
        parts.append(rand_inline_math(rng))
        parts.append(rand_words(rng, 3, 8))
    if rng.random() < 0.5:
        concept = rng.choice(
            ["standardmatrisen", "egenrummet", "karakteristiska polynomet"]
        )
        parts.append(f'#concept(name: "{concept}")')
        parts.append(rand_words(rng, 2, 6))
    return " ".join(parts) + "."


def rand_list(rng: random.Random, ordered: bool = False) -> str:
    items = []
    n = rng.randint(2, 4)
    for i in range(1, n + 1):
        prefix = f"{i}." if ordered else "-"
        items.append(f"{prefix} {rand_words(rng, 3, 7)} {rand_inline_math(rng)}")
    return "\n".join(items)


def rand_comment(rng: random.Random) -> str:
    if rng.random() < 0.65:
        return f"// TODO: {rand_words(rng, 3, 7)}"
    return f"/*\n{rand_words(rng, 4, 8)}\n{rand_block_math(rng).strip()}\n*/"


def rand_definition(rng: random.Random) -> str:
    title = rand_words(rng, 2, 4)
    body = f"{rand_text_paragraph(rng)}\n{rand_block_math(rng).strip()}"
    return f'#definition(title: "{title}")[\n{body}\n]'


def rand_example(rng: random.Random) -> str:
    body = (
        f"{rand_words(rng, 4, 8)} {rand_inline_math(rng)} och {rand_inline_math(rng)}.\n\n"
        f"{rand_words(rng, 3, 7)}\n{rand_block_math(rng).strip()}"
    )
    return f"#example[\n{body}\n]"


def rand_theorem_and_proof(rng: random.Random) -> list[str]:
    has_meta = rng.random() < 0.7
    label = f"thm-{rng.randint(100, 999)}"
    if has_meta:
        title = rand_words(rng, 2, 5)
        thm = (
            f'#theorem(title: "{title}", label: {label})[\n'
            f"{rand_text_paragraph(rng)}\n{rand_list(rng, ordered=False)}\n]"
        )
        proof = (
            f"#proof(of: {label})[\n"
            f"{rand_block_math(rng).strip()}\n{rand_words(rng, 3, 7)}\n]"
        )
    else:
        thm = (
            f"#theorem[\n{rand_text_paragraph(rng)}\n{rand_block_math(rng).strip()}\n]"
        )
        proof = f"#proof[\n{rand_text_paragraph(rng)}\n]"
    return [thm, proof]


def rand_figure(rng: random.Random) -> str:
    assets = [
        "res/kap3/o_transformation.svg",
        "res/kap3/o_projektion_på_linje.svg",
        "res/kap3/o_spegling_i_linje.svg",
        "res/kap3/o_projektion_i_plan.svg",
        "res/kap3/o_spegling_i_plan.svg",
    ]
    src = rng.choice(assets)
    height = rng.choice([200, 250, 350, 400])
    return f'#figure_img(src: "{src}", height: {height})'


def rand_table(rng: random.Random) -> str:
    rows = rng.randint(2, 4)
    cells = ["[Typ]", "[Matris]"]
    for _ in range(rows):
        label = rand_words(rng, 2, 4)
        a, b, c, d = [rng.randint(-3, 3) for _ in range(4)]
        mat = f"$$\n\\begin{{bmatrix}} {a} && {b} \\\\ {c} && {d} \\end{{bmatrix}}\n$$"
        cells.append(f"[{label}]")
        cells.append(f"[{mat.strip()}]")
    return "#table(columns: 2, header-rows: 1)" + "".join(cells)


def rand_plot(rng: random.Random) -> str:
    vx = round(rng.uniform(-2.5, 2.5), 2)
    vy = round(rng.uniform(-2.5, 2.5), 2)
    rot = round(rng.uniform(-3.14, 3.14), 2)
    k = round(rng.uniform(-2.0, 2.0), 2)
    caption = rand_words(rng, 2, 4)
    return (
        f'#plot(xmin: -3, xmax: 3, ymin: -3, ymax: 3, caption: "{caption}")[\n'
        f'#param(name: "V_x", min: -3, max: 3, default: {vx})\n'
        f'#param(name: "V_y", min: -3, max: 3, default: {vy})\n'
        f'#param(name: "R", min: -6.2831853072, max: 6.2831853072, default: {rot})\n'
        f'#param(name: "k", min: -3, max: 3, default: {k})\n'
        '#vector(x: 0, y: 0, dx: "V_x", dy: "V_y", color: orange, width: 3)\n'
        '#vector(x: 0, y: 0, dx: "V_x * cos(R) - V_y * sin(R)", dy: "V_x * sin(R) + V_y * cos(R)", color: red, width: 3)\n'
        '#vector(x: 0, y: 0, dx: "V_x * k", dy: "V_y", color: blue, width: 3)\n'
        '#vector(x: 0, y: 0, dx: "V_x + k * V_y", dy: "V_y", color: green, width: 3)\n'
        "]"
    )


def generate_test_document(seed: int, sections: int = 3) -> str:
    rng = random.Random(seed)
    blocks: list[str] = [f"#h1[{rand_words(rng, 2, 4)}]", rand_comment(rng)]

    element_factories = [
        lambda: [rand_definition(rng)],
        lambda: [rand_example(rng)],
        lambda: rand_theorem_and_proof(rng),
        lambda: [rand_figure(rng)],
        lambda: [rand_table(rng)],
        lambda: [rand_plot(rng)],
        lambda: [rand_text_paragraph(rng)],
        lambda: [rand_list(rng, ordered=rng.choice([False, True]))],
        lambda: [rand_comment(rng)],
    ]

    for _ in range(sections):
        blocks.append(f"#h2[{rand_words(rng, 2, 5)}]")
        blocks.append(rand_text_paragraph(rng))

        num_elements = rng.randint(4, 7)
        for _ in range(num_elements):
            factory = rng.choice(element_factories)
            blocks.extend(factory())

        if rng.random() < 0.6:
            blocks.append(f"#h3[{rand_words(rng, 2, 4)}]")
            blocks.append(rand_text_paragraph(rng))

    return "\n\n".join(blocks) + "\n"


def main() -> None:
    parser = argparse.ArgumentParser(
        description="Generate a synthetic markup test file using a deterministic seed."
    )
    parser.add_argument(
        "--seed", type=int, default=42, help="Random seed (default: 42)"
    )
    parser.add_argument(
        "--sections", type=int, default=3, help="Number of #h2 sections (default: 3)"
    )
    parser.add_argument(
        "--output",
        type=Path,
        default=Path("generated_test_doc.txt"),
        help="Output file path (default: generated_test_doc.txt)",
    )
    args = parser.parse_args()

    content = generate_test_document(seed=args.seed, sections=args.sections)
    args.output.write_text(content, encoding="utf-8")
    print(f"Wrote {args.output} using seed={args.seed}")


if __name__ == "__main__":
    main()
