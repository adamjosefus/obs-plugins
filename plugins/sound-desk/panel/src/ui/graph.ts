import { type PointerEvent, useLayoutEffect, useRef, useState } from "react";

export type Point = { readonly x: number; readonly y: number };

/** An SVG that is drawn in real pixels, and whose handles can be dragged. */
export const useGraph = <Handle extends string>(
  onDrag: (handle: Handle, at: Point) => void,
  onDoubleClick?: (handle: Handle) => void,
) => {
  const ref = useRef<SVGSVGElement>(null);
  const [size, setSize] = useState({ width: 800, height: 400 });
  const [dragged, setDragged] = useState<Handle | null>(null);
  const [touched, setTouched] = useState<Handle | null>(null);

  // Measured before the first paint, or the handles would jump right after it.
  useLayoutEffect(() => {
    const svg = ref.current;
    if (!svg) return;
    const fit = ({ width, height }: { readonly width: number; readonly height: number }) => {
      if (width > 0 && height > 0) setSize({ width, height });
    };
    fit(svg.getBoundingClientRect());
    const observer = new ResizeObserver(([entry]) => {
      if (entry) fit(entry.contentRect);
    });
    observer.observe(svg);
    return () => observer.disconnect();
  }, []);

  const grab = (handle: Handle) => (event: PointerEvent<SVGElement>) => {
    // Clicks on the empty graph are not for any handle.
    event.stopPropagation();
    event.currentTarget.ownerSVGElement?.setPointerCapture(event.pointerId);
    setDragged(handle);
    setTouched(handle);
  };

  const release = () => setDragged(null);

  const svgProps = {
    ref,
    viewBox: `0 0 ${size.width} ${size.height}`,
    onPointerMove: (event: PointerEvent<SVGSVGElement>) => {
      if (dragged === null) return;
      const box = event.currentTarget.getBoundingClientRect();
      onDrag(dragged, { x: event.clientX - box.left, y: event.clientY - box.top });
    },
    onPointerDown: () => setTouched(null),
    // While a handle is held, the graph itself receives its clicks.
    onDoubleClick: () => {
      if (touched !== null) onDoubleClick?.(touched);
    },
    onPointerUp: release,
    onPointerCancel: release,
  };

  return { size, svgProps, grab, dragged };
};

export const path = (points: ReadonlyArray<Point>): string =>
  points.map(({ x, y }, i) => `${i === 0 ? "M" : "L"}${x.toFixed(1)} ${y.toFixed(1)}`).join("");
