import type { BaseLayoutProps } from "fumadocs-ui/layouts/shared";
import { appName, repository } from "./shared";

export function baseOptions(): BaseLayoutProps {
  return {
    nav: {
      title: (
        <>
          <svg aria-hidden="true" width="22" height="22" viewBox="0 0 32 32">
            <path d="M2 9 16 2 30 9 16 16Z" className="fill-fd-primary" />
            <path d="m2 14 14 7 14-7v4l-14 7-14-7Z" fill="currentColor" />
            <path d="m2 22 14 7 14-7" fill="none" stroke="currentColor" strokeWidth="3.5" />
          </svg>
          {appName}
        </>
      ),
    },
    githubUrl: repository,
    themeSwitch: { mode: "light-dark-system" },
  };
}
