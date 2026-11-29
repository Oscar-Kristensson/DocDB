import type { FigureSetup } from '../../runtime';

// Bit order: g f e d c b a
const SEGMENT_MAP: Record<string, number> = {
  '0': 0b0111111,
  '1': 0b0000110,
  '2': 0b1011011,
  '3': 0b1001111,
  '4': 0b1100110,
  '5': 0b1101101,
  '6': 0b1111101,
  '7': 0b0000111,
  '8': 0b1111111,
  '9': 0b1101111,
  '-': 0b1000000,
  ' ': 0b0000000,
};

const SEGMENTS = ['a', 'b', 'c', 'd', 'e', 'f', 'g'] as const;
const DUNIT_ANIM_STAGGER: number = 300; // ms

function renderDigit(svgElement: SVGGElement, char: string): void {
  const mask = SEGMENT_MAP[char] ?? 0;

  SEGMENTS.forEach((segName, index) => {
    const isOn = Boolean((mask >> index) & 1);
    const el = svgElement.querySelector(`[data-seg="${segName}"]`);
    el?.classList.toggle('on', isOn);
  });
}




const setup: FigureSetup = ({ svg }) => {
    const segment7_displays = svg.querySelectorAll(".segment_display")

    const duints = svg.querySelectorAll(".dunit")
    duints.forEach((dunit, index) => {
        if (dunit instanceof SVGGElement) {
            dunit.style.animationDelay = `${DUNIT_ANIM_STAGGER * (duints.length - index)}ms`
        }
    })



    function render7SegDisplays() {
        const now: Date = new Date();

        // Pad to ensure it's always 2 characters (e.g., "07" instead of "7")
        const hours: string = String(now.getHours()).padStart(2, "0");
        const minutes: string = String(now.getMinutes()).padStart(2, "0");
        const seconds: string = String(now.getSeconds()).padStart(2, "0");

        // Combine into an hhmmss string (e.g., "143005")
        const hhmmss: string = `${hours}${minutes}${seconds}`;

        segment7_displays.forEach((disp, index: number) => {
            if (disp instanceof SVGGElement) {
                renderDigit(disp, hhmmss[index])

            }
        })



    }

    setInterval(render7SegDisplays, 1000);







};

export default setup;
