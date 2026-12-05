declare module 'marked-terminal' {
    import type { MarkedExtension } from 'marked'
    export function markedTerminal(options?: {
        paragraph?: (text: string) => string
        listitem?: (text: string) => string
        text?: (text: string) => string
    }): MarkedExtension
}
