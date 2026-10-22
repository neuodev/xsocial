import { Logo } from "@xsocial/ui";
import type { ReactNode } from "react";

// The whole window before the app opens (app.tsx, `Door`): the wordmark over one hairline card,
// centred, holding what the user must do first (sign in, or join or create an org).
//
//              ✕ Xsocial
//   ┌─────────────────────────────┐
//   │ Sign in                     │
//   │ To your Xsocial account.    │
//   │ [Email          ]           │
//   │ …                           │
//   └─────────────────────────────┘
export function Welcome({
	title,
	help,
	children,
}: {
	title: string;
	help: string;
	children: ReactNode;
}) {
	return (
		<main className="flex min-h-screen flex-col items-center justify-center gap-8 px-6 py-10">
			<Logo />
			<section className="flex w-full max-w-sm flex-col gap-5 rounded-md border border-hairline bg-canvas-elevated p-6">
				<div>
					<h1 className="text-heading-md text-ink">{title}</h1>
					<p className="mt-1 text-body-sm text-mute">{help}</p>
				</div>
				{children}
			</section>
		</main>
	);
}
