import { useEffect, useState } from "react";
import * as api from "../../lib/api";
import { Icon } from "../../components/Icon";
import type { ProjectPage } from "../../lib/types";

/** Bildergalerie, Beschreibung und Links eines Projekts im Detailblatt.
 *  Die Beschreibung kommt vom Backend schon in schlichte Bloecke zerlegt;
 *  hier wird nichts als HTML eingesetzt. */
export function ProjectBody({ provider, projectId }: { provider: string; projectId: string }) {
  const [page, setPage] = useState<ProjectPage | null>(null);
  const [failed, setFailed] = useState(false);
  const [shown, setShown] = useState(0);
  const [more, setMore] = useState(false);

  useEffect(() => {
    let weg = false;
    setPage(null); setFailed(false); setShown(0); setMore(false);
    api.discover.page(provider, projectId)
      .then((p) => { if (!weg) setPage(p); })
      .catch(() => { if (!weg) setFailed(true); });
    return () => { weg = true; };
  }, [provider, projectId]);

  if (failed) return null;
  if (!page) return <div className="pbody__skel skel" />;

  const image = page.gallery[shown];
  const blocks = more ? page.blocks : page.blocks.slice(0, 14);

  return (
    <div className="pbody">
      {image && (
        <figure className="gallery">
          <img className="gallery__main" src={image.url} alt={image.title} loading="lazy" />
          {image.title && <figcaption>{image.title}</figcaption>}
          {page.gallery.length > 1 && (
            <div className="gallery__thumbs">
              {page.gallery.map((g, i) => (
                <button key={g.url} className={`gallery__thumb${i === shown ? " is-on" : ""}`}
                        onClick={() => setShown(i)} aria-label={g.title || `Bild ${i + 1}`}>
                  <img src={g.url} alt="" loading="lazy" />
                </button>
              ))}
            </div>
          )}
        </figure>
      )}

      {page.links.length > 0 && (
        <div className="pbody__links">
          {page.links.map((l) => (
            <button key={l.url} className="pbody__link" onClick={() => void api.system.openExternal(l.url)}>
              {l.label}<Icon name="chevron" size={12} />
            </button>
          ))}
        </div>
      )}

      <div className="pbody__text">
        {blocks.map((b, i) => {
          switch (b.kind) {
            case "heading": return <h3 key={i}>{b.text}</h3>;
            case "item":    return <p key={i} className="pbody__item">{b.text}</p>;
            case "image":   return <img key={i} className="pbody__img" src={b.url} alt={b.alt} loading="lazy" />;
            default:        return <p key={i}>{b.text}</p>;
          }
        })}
      </div>
      {page.blocks.length > 14 && !more && (
        <button className="pbody__more" onClick={() => setMore(true)}>Ganze Beschreibung lesen</button>
      )}
    </div>
  );
}
