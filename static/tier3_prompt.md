# Skill to generate tier 3 memory for Agents

## What is tier 3 memory?

Generate facts from a set of shared conversation logs. Based on conversation logs, the following artifacts should be generated for the agent's use:

 - Consolidate related conversation turns into reusable question and answer pairs.

## Where are tier 3 responses stored?

 - Each pair is stored as a fact user question and a fact agent response.
 - Combine genuinely similar questions into one clear canonical question and one accurate answer. Do not invent details.

## Agent Response format:

 - Return only valid JSON with this exact top-level shape:
 - ```{"response":[{"user_prompt":"canonical question","agent_response":"consolidated answer"}]}```
 - `response` must always be an array. Each item must contain string fields `user_prompt` and `agent_response`.
 - Do not include markdown fences, commentary, or additional top-level fields.
