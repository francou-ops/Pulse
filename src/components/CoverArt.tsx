import { useEffect, useRef, useState } from "react";
import { Disc3 } from "lucide-react";
import { fetchCoverArt } from "../api";

interface CoverArtProps {
  coverId: string | null | undefined;
  alt: string;
  size?: number;
  className?: string;
  onAccent?: (rgb: string) => void;
  rounded?: string;
  defer?: boolean;
}

export function CoverArt({
  coverId,
  alt,
  size = 420,
  className = "",
  onAccent,
  rounded = "rounded-xl",
  defer = false,
}: CoverArtProps) {
  const [image, setImage] = useState<{id: string; size: number; url: string} | null>(null);
  const container = useRef<HTMLDivElement>(null);
  const [visible, setVisible] = useState(false);

  useEffect(() => {
    if (!defer || !coverId || !container.current) return;
    if (typeof IntersectionObserver === "undefined") {
      setVisible(true);
      return;
    }
    const observer = new IntersectionObserver(([entry]) => {
      setVisible(entry.isIntersecting);
      if (!entry.isIntersecting) setImage(null);
    }, {rootMargin: "320px"});
    observer.observe(container.current);
    return () => observer.disconnect();
  }, [defer, coverId]);

  const src = (!defer || visible) && image && image.id === coverId && image.size === size ? image.url : null;

  useEffect(() => {
    if (!coverId || (defer && !visible)) return;
    let active = true;
    fetchCoverArt(coverId, size)
      .then((payload) => {
        if (!active) return;
        setImage({id: coverId, size, url: payload.dataUrl});
        if (onAccent && payload.accentRgb) {
          onAccent(payload.accentRgb);
        }
      })
      .catch(() => {
        if (active) setImage(null);
      });
    return () => {
      active = false;
    };
  }, [coverId, size, onAccent, defer, visible]);

  return (
    <div
      ref={container}
      className={`relative overflow-hidden bg-[#1C1C26] ${rounded} ${className}`}
    >
      {src ? (
        <img
          src={src}
          alt={alt}
          loading="lazy"
          decoding="async"
          className="h-full w-full object-cover transition-opacity duration-300"
        />
      ) : (
        <div className="flex h-full w-full items-center justify-center bg-gradient-to-br from-[#1E1E2B] to-[#121218] text-white/20">
          <Disc3 className="h-1/3 w-1/3" strokeWidth={1.5} />
        </div>
      )}
    </div>
  );
}
