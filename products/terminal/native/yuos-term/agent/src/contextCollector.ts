export interface ContextCollector {
    cwd: string
    getOutputSince(checkpoint: number): { text: string; checkpoint: number }
}
