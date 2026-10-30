// CSS custom properties set inline, which React passes on as they are but its types leave out:
// `style={{ "--token-light": "#399ee6" }}`, as a code token sets its colour in each theme
// (patch.tsx), read by styles.css.
import "react";

declare module "react" {
	interface CSSProperties {
		[property: `--${string}`]: string | undefined;
	}
}
