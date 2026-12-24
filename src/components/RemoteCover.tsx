import { useEffect, useState } from "react";
import { Disc3 } from "lucide-react";
import { api } from "../api";

export function RemoteCover({ url, alt }: { url: string | null; alt: string }) {
  const [src, setSrc] = useState<{ url: string; dataUrl: string } | null>(null);

  useEffect(() => {
    let active = true;
    if (!url) {
      setSrc(null);
      return;
    }
    api
      .fetchRemoteImage(url)
      .then((res) => {
        if (active) setSrc({ url, dataUrl: res.dataUrl });
      })
      .catch(() => {
        if (active) setSrc(null);
      });
    return () => {
      active = false;
    };
  }, [url]);

  return (
    <div className="relative h-full w-full overflow-hidden rounded-xl bg-[#1C1C26]">
      {src && src.url === url ? (
        <img
          src={src.dataUrl}
          alt={alt}
          loading="lazy"
          decoding="async"
          className="h-full w-full object-cover"
        />
      ) : (
        <div className="flex h-full w-full items-center justify-center text-white/20">
          <Disc3 className="h-1/3 w-1/3" strokeWidth={1.5} />
        </div>
      )}
    </div>
  );
}
