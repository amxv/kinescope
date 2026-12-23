const name = "kinescope";
const description = "Record a screen and find out what changed, when and where. For coding agents that check their own work.";
const repoUrl = "https://github.com/amxv/kinescope";

export const install = "curl -fsSL https://kinescope.ashray.xyz/install.sh | sh";

export const siteConfig = {
  name,
  strapline: "A screen recorder for coding agents",
  description,
  repoUrl,
  accentColor: "#c93a00",
  accentColorDark: "#ff7a45",
  footerSections: [
    { title: name, text: description },
    { title: "Install", text: "One small program for Macs with Apple silicon and for Linux with X11." },
    { title: "Repository", linkPrefix: "Source: ", linkHref: repoUrl, linkLabel: repoUrl.replace("https://", "") }
  ]
} as const;

export const docCategories = ["Start", "Guides", "Reference"] as const;

export const primaryNav = [
  { href: "/docs", label: "Docs" },
  { href: "/changelog", label: "Changelog" },
  { href: repoUrl, label: "GitHub", external: true }
];
