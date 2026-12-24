import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import type { Album } from "../types";

const gap = 20;
const overscan = 2;

export function AlbumGrid({ albums, renderAlbum }: {
  albums: Album[];
  renderAlbum: (album: Album) => ReactNode;
}) {
  const grid = useRef<HTMLDivElement>(null);
  const [range, setRange] = useState({ columns: 2, pitch: 200, first: 0, end: 6 });

  useLayoutEffect(() => {
    const element = grid.current;
    const viewport = element?.closest<HTMLElement>(".tinta-body");
    if (!element || !viewport) return;
    let frame = 0;
    function schedule() {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(update);
    }
    function update() {
      if (!element || !viewport) return;
      const width = element.clientWidth;
      const screen = window.innerWidth;
      const columns = screen >= 1536 ? 6 : screen >= 1280 ? 5 : screen >= 1024 ? 4 : screen >= 640 ? 3 : 2;
      const cardWidth = (width - gap * (columns - 1)) / columns;
      const pitch = Math.max(80, cardWidth + 52 + gap);
      const rows = Math.ceil(albums.length / columns);
      const offset = viewport.getBoundingClientRect().top - element.getBoundingClientRect().top;
      const end = Math.min(rows, Math.max(0, Math.ceil((offset + viewport.clientHeight) / pitch) + overscan));
      const first = Math.min(end, Math.max(0, Math.floor(offset / pitch) - overscan));
      setRange(previous => previous.columns === columns && previous.pitch === pitch &&
        previous.first === first && previous.end === end ? previous : { columns, pitch, first, end });
    }
    const observer = new ResizeObserver(schedule);
    observer.observe(viewport);
    observer.observe(element);
    viewport.addEventListener("scroll", schedule, { passive: true });
    update();
    return () => {
      cancelAnimationFrame(frame);
      observer.disconnect();
      viewport.removeEventListener("scroll", schedule);
    };
  }, [albums.length]);

  const { columns, pitch, first, end } = range;
  const rows = Math.ceil(albums.length / columns);
  return <div ref={grid} style={{ minHeight: Math.max(0, rows * pitch - gap) }}>
    <div className="grid" style={{
      paddingTop: Math.min(first, rows) * pitch,
      gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))`,
      gridAutoRows: pitch - gap,
      gap,
    }}>
      {albums.slice(first * columns, end * columns).map(renderAlbum)}
    </div>
  </div>;
}
