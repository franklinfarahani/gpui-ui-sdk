import { asMarkdown } from "fumadocs-core/server";
import open from "../../../../assets/gallery-select.png";
import closed from "../../../../assets/gallery.png";

export default function Gallery() {
  if (asMarkdown())
    return "The desktop capture shows Grace Hopper selected and Alan Turing disabled.";
  return (
    <figure className="not-prose my-5 group">
      <figcaption className="mb-3 flex flex-wrap items-center gap-3 text-sm text-fd-muted-foreground">
        <span className="me-auto">Desktop capture</span>
        <label>
          <input type="radio" name="state" defaultChecked /> Open
        </label>
        <label>
          <input type="radio" name="state" id="closed" /> Closed
        </label>
      </figcaption>
      <a
        href={open.src}
        className="group-has-[#closed:checked]:hidden"
        title="Open full-size capture"
      >
        <img
          className="w-full rounded-lg border"
          src={open.src}
          width={open.width}
          height={open.height}
          alt="Host list with Grace Hopper selected and Alan Turing disabled"
        />
      </a>
      <a
        href={closed.src}
        className="hidden group-has-[#closed:checked]:block"
        title="Open full-size capture"
      >
        <img
          className="w-full rounded-lg border"
          src={closed.src}
          width={closed.width}
          height={closed.height}
          alt="Host selector showing Grace Hopper in the meeting scheduler"
        />
      </a>
    </figure>
  );
}
