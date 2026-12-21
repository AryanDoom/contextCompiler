import { dirname, resolve } from "node:path"
import { fileURLToPath } from "node:url"

const compilerDirectory = resolve(dirname(fileURLToPath(import.meta.url)), "../..")

function describe(message) {
  const role = message.info?.role ?? "unknown"
  const parts = Array.isArray(message.parts) ? message.parts : []
  const text = parts
    .filter((part) => part?.type === "text" && typeof part.text === "string")
    .map((part) => part.text)
    .join("\n")
  const hasNonTextPart = parts.some((part) => part?.type !== "text")
  return {
    id: message.info?.id,
    role,
    text,
    protected: hasNonTextPart || (role !== "user" && role !== "assistant"),
  }
}

async function runCompiler(request) {
  const binary = process.env.CONTEXT_COMPILER_BIN
  const command = binary || "cargo"
  const args = binary
    ? []
    : ["run", "--quiet", "--features", "sqlite", "--bin", "context-compiler", "--"]
  const child = Bun.spawn([command, ...args], {
    cwd: compilerDirectory,
    stdin: "pipe",
    stdout: "pipe",
    stderr: "pipe",
  })
  child.stdin.write(JSON.stringify(request))
  child.stdin.end()
  const [stdout, stderr, exitCode] = await Promise.all([
    new Response(child.stdout).text(),
    new Response(child.stderr).text(),
    child.exited,
  ])
  if (exitCode !== 0) throw new Error(stderr.trim() || `compiler exited with code ${exitCode}`)
  return JSON.parse(stdout)
}

export default async function ContextCompilerPlugin() {
  const configuredBudget = Number(process.env.CONTEXT_COMPILER_TOKEN_BUDGET ?? "8192")
  const tokenBudget = Number.isSafeInteger(configuredBudget) && configuredBudget > 0
    ? configuredBudget
    : 8192

  return {
    "experimental.chat.messages.transform": async (input, output) => {
      const messages = output.messages
      let latestUserIndex = -1
      for (let index = messages.length - 1; index >= 0; index -= 1) {
        if (messages[index]?.info?.role === "user") {
          latestUserIndex = index
          break
        }
      }
      if (latestUserIndex < 0) return

      const compileMessages = messages.map((message, index) => {
        const summary = describe(message)
        return {
          id: summary.id ?? `opencode-message-${index}`,
          role: summary.role,
          text: summary.text,
          protected: summary.protected,
          latest_user_message: index === latestUserIndex,
        }
      })

      try {
        const result = await runCompiler({
          project_id: compilerDirectory.toLowerCase(),
          project_directory: compilerDirectory,
          session_id: input?.sessionID ?? "opencode-session",
          token_budget: tokenBudget,
          messages: compileMessages,
        })
        const selected = new Set(result.selected_message_ids)
        let carrierIndex = result.context_text
          ? messages.findIndex((message, index) =>
              index < latestUserIndex &&
              message?.info?.role === "user" &&
              !compileMessages[index].protected,
            )
          : -1
        if (result.context_text) {
          if (carrierIndex < 0) carrierIndex = latestUserIndex
          const carrier = messages[carrierIndex]
          if (!Array.isArray(carrier.parts)) carrier.parts = []
          const contextPart = {
            type: "text",
            text: `Earlier context selected by contextCompiler:\n${result.context_text}`,
          }
          if (carrierIndex === latestUserIndex) {
            carrier.parts.unshift(contextPart)
          } else {
            carrier.parts.splice(0, carrier.parts.length, contextPart)
          }
        }

        const kept = messages.filter((message, index) => {
          const normalized = compileMessages[index]
          return (
            (carrierIndex < 0 && selected.has(normalized.id)) ||
            normalized.protected ||
            normalized.latest_user_message ||
            index === carrierIndex
          )
        })
        // OpenCode v1 keeps the original array reference, so mutate it in place.
        messages.splice(0, messages.length, ...kept)
        console.info(
          `[context-compiler] kept ${result.selected_count}, omitted ${result.omitted_count}, estimated ${result.estimated_context_tokens} context tokens`,
        )
      } catch (error) {
        // Preserve the original request if the optional compiler is unavailable.
        console.warn(`[context-compiler] compilation skipped: ${String(error)}`)
      }
    },
  }
}
