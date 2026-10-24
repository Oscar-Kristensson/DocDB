import type { FigureSetup } from '../../runtime';

const AXIS_STAGGER_DELAY = 0.25 //s
const GRAPH_STAGGER_DELAY = 0.5 //s


function drawPath(path: SVGPathElement, anmDuration: string, anmDelay: string, reverse: boolean) {
    console.log("DrawPath!");
    const length = path.getTotalLength();

    // Set CSS variables dynamically
    path.style.setProperty('--path-length', `${length}px`);
    path.style.strokeDasharray = `${length}px`;
    path.style.strokeDashoffset = `${reverse ? -length : length}px`;
    path.style.animation = `draw-line ${anmDuration} ease-out forwards ${anmDelay}`;
}

const setup: FigureSetup = ({ svg }) => {
    const graphs = svg.querySelectorAll(".graph");
    const heads = svg.querySelectorAll(".head");

    const axies = svg.querySelectorAll(".axis");
    axies.forEach((axis, i) => {
        if (!(axis instanceof SVGPathElement)) {
            console.warn("Graph was not a path!");
            return;
        }

        drawPath(axis, "1s", `${i * AXIS_STAGGER_DELAY}s`, i%2 === 0);
    })



    graphs.forEach((graph: Element, i: number) => {
        if (!(graph instanceof SVGPathElement)) {
            console.warn("Graph was not a path!");
            return;
        }

        drawPath(graph, `2s`, `${(i + axies.length) * GRAPH_STAGGER_DELAY}s`, false);

    })

};

export default setup;
