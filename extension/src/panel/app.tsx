import { Logo } from "@desktop/components/logo";

import { Profile } from "@/panel/profile";
import { useActiveTab } from "@/panel/tab";

// The side panel: the Xsocial header, then where the profile in the current tab stands.
export function App() {
	return (
		<div className="flex min-h-screen flex-col">
			<header className="border-b border-hairline px-4 py-3">
				<Logo />
			</header>
			<main className="flex-1 p-4">
				<Current />
			</main>
		</div>
	);
}

// The profile beside the panel, once the tab has been read.
function Current() {
	const tab = useActiveTab();
	if (!tab) return null;
	return <Profile tab={tab} />;
}
