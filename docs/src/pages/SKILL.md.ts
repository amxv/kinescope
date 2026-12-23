// The skill for agents, as it is in every release.
import skill from "../../../skills/kinescope/SKILL.md?raw";

export const GET = () => new Response(skill, { headers: { "Content-Type": "text/markdown; charset=utf-8" } });
