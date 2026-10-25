import type { Linkedin } from "@/api";

// An account connected to Publora, by the name Publora knows it by: its display name, else its
// username, else its id.
//
// | displayName | username | platformId          | name          |
// | ----------- | -------- | ------------------- | ------------- |
// | "Jane Doe"  | "jane"   | "linkedin-Tz9W5i6Z" | "Jane Doe"    |
// | null        | "jane"   | "twitter-1"         | "jane"        |
// | null        | null     | "threads-2"         | "threads-2"   |
export function connectionName(connection: Linkedin): string {
	if (connection.displayName) return connection.displayName;
	if (connection.username) return connection.username;
	return connection.platformId;
}
