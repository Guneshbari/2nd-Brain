export interface EmojiEntry {
  shortcode: string;
  emoji: string;
}

export const EMOJI_LIST: EmojiEntry[] = [
  { shortcode: "smile", emoji: "😄" },
  { shortcode: "grin", emoji: "😁" },
  { shortcode: "joy", emoji: "😂" },
  { shortcode: "wink", emoji: "😉" },
  { shortcode: "heart", emoji: "❤️" },
  { shortcode: "fire", emoji: "🔥" },
  { shortcode: "rocket", emoji: "🚀" },
  { shortcode: "sparkles", emoji: "✨" },
  { shortcode: "star", emoji: "⭐" },
  { shortcode: "check", emoji: "✅" },
  { shortcode: "white_check_mark", emoji: "✅" },
  { shortcode: "x", emoji: "❌" },
  { shortcode: "warning", emoji: "⚠️" },
  { shortcode: "info", emoji: "ℹ️" },
  { shortcode: "bulb", emoji: "💡" },
  { shortcode: "brain", emoji: "🧠" },
  { shortcode: "book", emoji: "📖" },
  { shortcode: "books", emoji: "📚" },
  { shortcode: "memo", emoji: "📝" },
  { shortcode: "notebook", emoji: "📓" },
  { shortcode: "pin", emoji: "📌" },
  { shortcode: "paperclip", emoji: "📎" },
  { shortcode: "link", emoji: "🔗" },
  { shortcode: "lock", emoji: "🔒" },
  { shortcode: "key", emoji: "🔑" },
  { shortcode: "folder", emoji: "📁" },
  { shortcode: "file", emoji: "📄" },
  { shortcode: "search", emoji: "🔍" },
  { shortcode: "gear", emoji: "⚙️" },
  { shortcode: "wrench", emoji: "🔧" },
  { shortcode: "zap", emoji: "⚡" },
  { shortcode: "target", emoji: "🎯" },
  { shortcode: "trophy", emoji: "🏆" },
  { shortcode: "medal", emoji: "🏅" },
  { shortcode: "tada", emoji: "🎉" },
  { shortcode: "clap", emoji: "👏" },
  { shortcode: "thumbsup", emoji: "👍" },
  { shortcode: "thumbsdown", emoji: "👎" },
  { shortcode: "wave", emoji: "👋" },
  { shortcode: "ok", emoji: "👌" },
  { shortcode: "eyes", emoji: "👀" },
  { shortcode: "thinking", emoji: "🤔" },
  { shortcode: "sunglasses", emoji: "😎" },
  { shortcode: "partying", emoji: "🥳" },
  { shortcode: "coffee", emoji: "☕" },
  { shortcode: "tea", emoji: "🍵" },
  { shortcode: "pizza", emoji: "🍕" },
  { shortcode: "calendar", emoji: "📅" },
  { shortcode: "clock", emoji: "🕒" },
  { shortcode: "hourglass", emoji: "⏳" },
  { shortcode: "alarm", emoji: "⏰" },
  { shortcode: "bug", emoji: "🐛" },
  { shortcode: "hammer", emoji: "🔨" },
  { shortcode: "shield", emoji: "🛡️" },
  { shortcode: "compass", emoji: "🧭" },
  { shortcode: "map", emoji: "🗺️" },
  { shortcode: "globe", emoji: "🌍" },
  { shortcode: "sun", emoji: "☀️" },
  { shortcode: "moon", emoji: "🌙" },
  { shortcode: "cloud", emoji: "☁️" },
  { shortcode: "rainbow", emoji: "🌈" },
  { shortcode: "seedling", emoji: "🌱" },
  { shortcode: "tree", emoji: "🌳" },
  { shortcode: "flower", emoji: "🌸" },
  { shortcode: "music", emoji: "🎵" },
  { shortcode: "camera", emoji: "📷" },
  { shortcode: "art", emoji: "🎨" },
  { shortcode: "chart", emoji: "📊" },
  { shortcode: "money", emoji: "💰" },
  { shortcode: "gem", emoji: "💎" },
  { shortcode: "crown", emoji: "👑" },
  { shortcode: "magic", emoji: "🪄" },
  { shortcode: "robot", emoji: "🤖" },
  { shortcode: "laptop", emoji: "💻" },
  { shortcode: "phone", emoji: "📱" },
  { shortcode: "email", emoji: "📧" },
  { shortcode: "speech", emoji: "💬" },
  { shortcode: "bell", emoji: "🔔" },
  { shortcode: "bookmark", emoji: "🔖" },
  { shortcode: "tag", emoji: "🏷️" },
  { shortcode: "todo", emoji: "☑️" },
  { shortcode: "plus", emoji: "➕" },
  { shortcode: "minus", emoji: "➖" },
  { shortcode: "question", emoji: "❓" },
  { shortcode: "exclamation", emoji: "❗" },
  { shortcode: "100", emoji: "💯" },
  { shortcode: "arrow_right", emoji: "➡️" },
  { shortcode: "arrow_left", emoji: "⬅️" },
  { shortcode: "arrow_up", emoji: "⬆️" },
  { shortcode: "arrow_down", emoji: "⬇️" },
  { shortcode: "red_circle", emoji: "🔴" },
  { shortcode: "orange_circle", emoji: "🟠" },
  { shortcode: "yellow_circle", emoji: "🟡" },
  { shortcode: "green_circle", emoji: "🟢" },
  { shortcode: "blue_circle", emoji: "🔵" },
  { shortcode: "purple_circle", emoji: "🟣" },
];

export const EMOJI_MAP: Map<string, string> = new Map(
  EMOJI_LIST.map((entry) => [entry.shortcode, entry.emoji])
);

export function searchEmojis(query: string, limit = 8): EmojiEntry[] {
  const q = query.trim().toLowerCase();
  if (!q) return EMOJI_LIST.slice(0, limit);
  const starts: EmojiEntry[] = [];
  const includes: EmojiEntry[] = [];
  for (const item of EMOJI_LIST) {
    if (item.shortcode.startsWith(q)) starts.push(item);
    else if (item.shortcode.includes(q)) includes.push(item);
  }
  return [...starts, ...includes].slice(0, limit);
}

export function resolveEmojiShortcode(shortcode: string): string | null {
  return EMOJI_MAP.get(shortcode.toLowerCase()) ?? null;
}
