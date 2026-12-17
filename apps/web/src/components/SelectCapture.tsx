import { asMarkdown } from "fumadocs-core/server";
import capture from "../../../../assets/select-example.png";

export default function SelectCapture() {
  if (asMarkdown())
    return "The desktop capture shows the open list with Alpha selected, Beta disabled and Gamma highlighted.";
  return (
    <figure className="not-prose my-5">
      <figcaption className="mb-3 text-sm text-fd-muted-foreground">
        Desktop capture, list open
      </figcaption>
      <a href={capture.src} title="Open full-size capture">
        <img
          className="rounded-lg border max-w-full h-auto"
          src={capture.src}
          width={capture.width}
          height={capture.height}
          alt="Letter list open. Alpha is selected, Beta is disabled and Gamma is highlighted. The Focus row reads list."
        />
      </a>
    </figure>
  );
}
