import type { StreamEvent } from './streamEvents'

export interface ChatMessage {
    role: 'system' | 'user' | 'assistant' | 'tool'
    content: string | null
    tool_calls?: {
        id: string
        type: 'function'
        function: { name: string; arguments: string }
    }[]
    tool_call_id?: string
}

export interface ToolDefinition {
    type: 'function'
    function: {
        name: string
        description: string
        parameters: Record<string, unknown>
    }
}

export interface IAIService {
    query(userQuery: string, terminalContext: string): Promise<string>
    streamWithTools(messages: ChatMessage[], tools: ToolDefinition[], signal?: AbortSignal): AsyncGenerator<StreamEvent>
}
