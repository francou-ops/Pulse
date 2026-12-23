import { useEffect, useState } from "react";
import { Disc3 } from "lucide-react";
import { fetchCoverArt } from "../api";

interface CoverArtProps {
  coverId: string | null | undefined;
  alt: string;
  size?: number;
  className?: string;
  onAccent?: (rgb: string) => void;
  rounded?: string;
}

export function CoverArt({
  coverId,
  alt,
  size = 420,
  className = "",
  onAccent,
  rounded = "rounded-xl",
}: CoverArtProps) {
  const [src, setSrc] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    if (!coverId) {
      setSrc(null);
      return;
    }
    fetchCoverArt(coverId, size)
      .then((payload) => {
        if (!active) return;
        setSrc(payload.dataUrl);
        if (onAccent && payload.accentRgb) {
          onAccent(payload.accentRgb);
        }
      })
      .catch(() => {
        if (active) setSrc(null);
      });
    return () => {
      active = false;
    };
  }, [coverId, size, onAccent]);

  return (
    <div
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
