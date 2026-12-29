import { asMarkdown } from "fumadocs-core/server";
import type { ReactNode } from "react";
import { lineUrl, sourceOf } from "@/lib/evidence";
import { isPlaceholder, reasonMeanings } from "@/lib/reasons";
import { fields, kebab, methods, sentence, tests, variants } from "@/lib/rust-api";

// API reference tables, built at build time from the Rust source and its doc comments.
// Like the upstream tables, each row is a name and type with the description under it.

/** Backticks become code. Intra-doc links such as [`Name`] keep their text. */
function text(children: string) {
  const plain = children.replace(/\[(`[^`]+`)\](?:\([^)]*\))?/g, "$1");
  return plain.split(/(`[^`]+`)/).map((part, index) =>
    part.startsWith("`") ? (
      <code key={index} className="rounded-md bg-fd-muted px-1 py-0.5 font-mono text-[0.875em]">
        {part.slice(1, -1)}
      </code>
    ) : (
      part
    ),
  );
}

interface Row {
  name: string;
  type?: string;
  returns?: string;
  text?: string;
  href?: string;
}

function rowList(rows: Row[], label: string) {
  return (
    <dl
      aria-label={label}
      className="not-prose my-6 divide-y overflow-hidden rounded-xl border text-sm"
    >
      {rows.map((row, index) => (
        <div key={`${row.name}-${index}`} className="flex flex-col gap-1.5 px-4 py-3">
          <dt className="flex flex-wrap items-baseline gap-x-3 gap-y-1">
            {row.href ? (
              <a href={row.href} className="hover:underline">
                <code className="font-mono text-[13px] font-medium">{row.name}</code>
              </a>
            ) : (
              <code className="font-mono text-[13px] font-medium">{row.name}</code>
            )}
            {row.type && (
              <code className="min-w-0 font-mono text-xs break-words text-fd-muted-foreground">
                {row.type}
                {row.returns ? ` -> ${row.returns}` : ""}
              </code>
            )}
          </dt>
          {row.text && (
            <dd className="leading-relaxed text-fd-muted-foreground">{text(row.text)}</dd>
          )}
        </div>
      ))}
    </dl>
  );
}

function check(what: string, rows: Row[]) {
  if (rows.length === 0) throw new Error(`${what} has no public entries to list`);
  return rows;
}

/** The public fields of a struct: a part's state, or a type's props. */
export function Fields({ file, name }: { file: string; name: string }) {
  asMarkdown();
  const source = sourceOf(file);
  const rows = fields(source, name).map<Row>((field) => ({
    name: field.name,
    type: field.type,
    text: field.doc,
    href: lineUrl(file, field.line),
  }));
  return rowList(check(`${file} struct ${name}`, rows), name);
}

/** The public variants of an enum. */
export function Variants({ file, name }: { file: string; name: string }) {
  asMarkdown();
  const source = sourceOf(file);
  const rows = variants(source, name).map<Row>((variant) => ({
    name: variant.name,
    type: variant.type,
    text: variant.doc,
    href: lineUrl(file, variant.line),
  }));
  return rowList(check(`${file} enum ${name}`, rows), name);
}

/**
 * The public methods of a type, which are its props or its controller methods.
 * `prefix` keeps the ones that start with it, such as `on_` for the events, and
 * `skip` leaves out names. A name in `skip` that doesn't exist fails the build.
 * `popupController` includes the methods declared by the shared Rust macro.
 */
export function Methods({
  file,
  of,
  prefix,
  skip = [],
  label = of,
  popupController = false,
}: {
  file: string;
  of: string;
  prefix?: string;
  skip?: string[];
  label?: string;
  popupController?: boolean;
}) {
  asMarkdown();
  const popupMacro = "src/popups/controller.rs";
  const found = methods(
    sourceOf(file),
    of,
    popupController ? { file: popupMacro, source: sourceOf(popupMacro) } : undefined,
  );
  for (const name of skip)
    if (!found.some((method) => method.name === name))
      throw new Error(`${file}: impl ${of} has no method "${name}" to skip`);
  const rows = found
    .filter((method) => !skip.includes(method.name) && (!prefix || method.name.startsWith(prefix)))
    .map<Row>((method) => ({
      name: method.name,
      type: method.type,
      returns: method.returns === "Self" ? "" : method.returns,
      text: method.doc,
      href: lineUrl(method.file ?? file, method.line),
    }));
  return rowList(check(`${file} impl ${of}`, rows), label);
}

/** The reasons a callback can report, checked against its Rust enum. */
export function Reasons({
  names,
  label,
  file = "src/kernel/change.rs",
  of = "ChangeReason",
}: {
  names: string[];
  label: string;
  file?: string;
  of?: string;
}) {
  asMarkdown();
  const known = variants(sourceOf(file), of);
  const rows = names.map<Row>((name) => {
    const variant = known.find((entry) => kebab(entry.name) === name);
    if (!variant) throw new Error(`${file}: ${of} has no reason "${name}"`);
    const doc = isPlaceholder(variant.doc) ? "" : variant.doc;
    return {
      name,
      text: doc || reasonMeanings[name] || "",
      href: lineUrl(file, variant.line),
    };
  });
  return rowList(rows, label);
}

/**
 * The tests of a file as sentences, each linked to its source. `only` picks tests
 * by name, in that order, and fails the build for a name the file lacks.
 */
export function Specs({
  file,
  only,
  except = [],
}: {
  file: string;
  only?: string[];
  except?: string[];
}) {
  asMarkdown();
  const all = tests(sourceOf(file));
  const named = (name: string) => {
    const found = all.find((test) => test.name === name);
    if (!found) throw new Error(`${file} has no test "${name}"`);
    return found;
  };
  for (const name of except) named(name);
  const list = (only ?? all.map((test) => test.name).filter((name) => !except.includes(name))).map(
    named,
  );
  const items: ReactNode[] = list.map((test) => (
    <li key={test.name} className="flex gap-2.5 px-4 py-2.5 leading-relaxed">
      <span aria-hidden className="text-fd-muted-foreground">
        ✓
      </span>
      <a href={lineUrl(file, test.line)} className="hover:underline">
        {sentence(test.name)}.
      </a>
    </li>
  ));
  return (
    <ul className="not-prose my-6 divide-y overflow-hidden rounded-xl border text-sm text-fd-muted-foreground">
      {items}
    </ul>
  );
}
