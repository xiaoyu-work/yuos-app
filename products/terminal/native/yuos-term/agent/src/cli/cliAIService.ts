import { spawn } from 'node:child_process'
import { createInterface } from 'node:readline'
import type { IAIService, ChatMessage, ToolDefinition } from '../ai.service'
import { EventType, StreamEvent } from '../streamEvents'

interface ToolCall {
    id: string
    name: string
    input: { name: string; arguments: Record<string, unknown> }
}

interface Response {
    text: string
    tool_calls: ToolCall[]
    provider_state?: string
    usage: { input_tokens: number; output_tokens: number }
}

type Frame = { event: 'text'; text: string } | { response: Response }

const TOOL_NAME = 'terminal_tool'

export class CLIAIService implements IAIService {
    private providerStates = new Map<string, string>()

    async query(userQuery: string, terminalContext: string): Promise<string> {
        let text = ''
        for await (const event of this.streamWithTools([
            { role: 'system', content: terminalContext },
            { role: 'user', content: userQuery },
        ], [])) {
            if (event.type === EventType.Content) text += event.value
            if (event.type === EventType.Error) throw new Error(event.value)
        }
        return text
    }

    async *streamWithTools(
        messages: ChatMessage[],
        tools: ToolDefinition[],
        signal?: AbortSignal,
    ): AsyncGenerator<StreamEvent> {
        signal?.throwIfAborted()
        const binary = process.env.YUOS_TERMINAL_BIN
        if (!binary) throw new Error('Terminal SDK bridge is not configured.')

        let system = messages.filter(m => m.role === 'system').map(m => m.content).join('\n\n')
        const request: Record<string, unknown> = {
            origin: 'external-content',
            prompt: JSON.stringify(messages.filter(m => m.role !== 'system')),
        }
        if (tools.length) {
            // The SDK admits 16 functions; ATerm has 17 plus optional MCP tools.
            // Gemini rejects a top-level anyOf, so per-tool schemas go in the system prompt.
            system += `\n\nCall tools through ${TOOL_NAME} with {name, arguments}. Available tools:\n`
                + tools.map(t => JSON.stringify({
                    name: t.function.name,
                    description: t.function.description,
                    arguments: t.function.parameters,
                })).join('\n')
            request.tools = [{
                name: TOOL_NAME,
                description: 'Execute one Terminal agent tool listed in the system prompt.',
                parameters: {
                    type: 'object',
                    properties: {
                        name: { type: 'string', enum: tools.map(t => t.function.name) },
                        arguments: { type: 'object', description: "Arguments matching the selected tool's schema." },
                    },
                    required: ['name', 'arguments'],
                },
            }]
        }
        request.system = system

        const lastAssistant = messages.findLastIndex(m => m.role === 'assistant')
        const assistant = messages[lastAssistant]
        const results = messages.slice(lastAssistant + 1)
        if (assistant?.tool_calls?.length && results.length && results.every(m => m.role === 'tool')) {
            const calls = assistant.tool_calls.map(call => ({
                id: call.id,
                name: TOOL_NAME,
                input: { name: call.function.name, arguments: JSON.parse(call.function.arguments) },
            }))
            const providerState = this.providerStates.get(calls[0].id)
            request.tool_turns = [{
                text: assistant.content || '',
                calls,
                results: results.map(result => ({
                    id: result.tool_call_id,
                    content: result.content || '',
                    is_error: /^(Error|Cancelled):/.test(result.content || ''),
                })),
                ...(providerState ? { provider_state: providerState } : {}),
            }]
            request.prompt = JSON.stringify(messages.slice(0, lastAssistant).filter(m => m.role !== 'system'))
        }

        const child = spawn(binary, ['--ai-chat'], {
            stdio: ['pipe', 'pipe', 'pipe'],
            detached: process.platform !== 'win32',
        })
        const completion = new Promise<number | null>((resolve, reject) => {
            child.once('error', reject)
            child.once('close', resolve)
        })
        // Install the rejection handler before consuming stdout.
        const completed = completion.then(code => ({ code }), error => ({ error }))
        let stderr = ''
        child.stderr.on('data', data => { stderr += data.toString() })
        const abort = () => {
            if (child.pid && child.exitCode === null && child.signalCode === null) {
                try {
                    if (process.platform === 'win32') child.kill('SIGTERM')
                    else process.kill(-child.pid, 'SIGTERM')
                } catch (error) {
                    if ((error as NodeJS.ErrnoException).code !== 'ESRCH') throw error
                }
            }
        }
        signal?.addEventListener('abort', abort, { once: true })
        child.stdin.on('error', error => {
            if ((error as NodeJS.ErrnoException).code !== 'EPIPE') {
                stderr += error.message
                abort()
            }
        })
        child.stdin.end(JSON.stringify(request))
        const lines = createInterface({ input: child.stdout, crlfDelay: Infinity })
        let response: Response | undefined
        try {
            for await (const line of lines) {
                const frame: Frame = JSON.parse(line)
                if ('event' in frame && frame.event === 'text' && typeof frame.text === 'string') {
                    yield { type: EventType.Content, value: frame.text }
                } else if ('response' in frame && !response) {
                    response = frame.response
                } else {
                    throw new Error('Invalid Terminal SDK stream frame.')
                }
            }
            const status = await completed
            signal?.throwIfAborted()
            if ('error' in status) throw status.error
            if (status.code !== 0) throw new Error(stderr.trim() || `SDK bridge exited with ${status.code}`)
            if (!response) throw new Error('SDK stream ended without a response.')
            for (const call of response.tool_calls) {
                if (call.name !== TOOL_NAME || !tools.some(t => t.function.name === call.input.name)) {
                    throw new Error(`Model requested an unavailable Terminal tool: ${call.name}`)
                }
                if (response.provider_state) this.providerStates.set(call.id, response.provider_state)
                yield {
                    type: EventType.ToolCall,
                    value: {
                        id: call.id,
                        function: { name: call.input.name, arguments: JSON.stringify(call.input.arguments) },
                    },
                }
            }
            yield {
                type: EventType.Usage,
                value: {
                    promptTokens: response.usage.input_tokens,
                    completionTokens: response.usage.output_tokens,
                    cachedTokens: 0,
                    totalTokens: response.usage.input_tokens + response.usage.output_tokens,
                },
            }
            yield { type: EventType.Finished, value: null }
        } finally {
            signal?.removeEventListener('abort', abort)
            lines.close()
            abort()
            await completed
        }
    }
}
