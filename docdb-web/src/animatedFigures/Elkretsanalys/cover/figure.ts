import type { FigureSetup } from '../../runtime';


const COMPONENT_STAGGER_DELAY = 0.5 //s
const WIRE_STAGGER_DELAY = 0.15 //s

const setup: FigureSetup = ({ svg }) => {
    const majorComponents = svg.querySelectorAll(".majorComponent");

    const wires = svg.querySelectorAll(".wire");

    majorComponents.forEach((component: Element, i: number) => {
        if (component instanceof SVGGElement) {
            component.style.animationDelay = `${(majorComponents.length - i) * COMPONENT_STAGGER_DELAY}s`;
        } else {
            console.log("Test!", component);
        }
    })

    wires.forEach((wire: Element, i: number) => {
        if (!(wire instanceof SVGPathElement)) {
            console.warn("Wire was not a path!");
            return;
        }

        const length = wire.getTotalLength();

        // Set CSS variables dynamically
        wire.style.setProperty('--path-length', `${length}px`);
        wire.style.strokeDasharray = `${length}px`;
        wire.style.strokeDashoffset = `-${length}px`;
        const delay = i * WIRE_STAGGER_DELAY + 3;
        wire.style.animation = `draw-line 350ms ease-out forwards ${delay}s`;


    })

};

export default setup;
