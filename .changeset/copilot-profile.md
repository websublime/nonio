---
default: patch
---

# Copilot CLI gets its own profile, and nonio knows the plugin's folder in any host

Copilot CLI is recognised by the name it sends (`copilot-cli`): the map says Copilot is working, and questions are asked in its chat. Copilot starts nonio in the plugin's folder, so the plugin's launcher now tells nonio which folder that is, and nonio asks the agent for the repo instead of taking the plugin for the project.
