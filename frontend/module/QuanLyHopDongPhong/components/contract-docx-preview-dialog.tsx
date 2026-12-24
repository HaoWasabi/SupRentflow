"use client"

import { useEffect, useRef, useState } from "react"
import { Download, FileText, Loader2 } from "lucide-react"
import { Button } from "@/components/ui/button"
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@/components/ui/dialog"
import { useLanguageStore } from "@/zustand/language-tranlator"
import { fetchContractDocx, saveContractDocx, type ContractDocxFile } from "../api/api-quan-ly-hop-dong"

interface ContractDocxPreviewDialogProps {
    contractId: number
    open: boolean
    onOpenChange: (open: boolean) => void
    onDownloaded?: () => void
}

export default function ContractDocxPreviewDialog({
    contractId,
    open,
    onOpenChange,
    onDownloaded,
}: ContractDocxPreviewDialogProps) {
    const { language } = useLanguageStore()
    const vi = language === "vi"
    const containerRef = useRef<HTMLDivElement>(null)
    const [file, setFile] = useState<ContractDocxFile | null>(null)
    const [loading, setLoading] = useState(false)
    const [error, setError] = useState<string | null>(null)
    const [reloadKey, setReloadKey] = useState(0)

    // Tải file khi mở dialog; đóng dialog thì bỏ file để lần sau lấy bản mới nhất.
    useEffect(() => {
        if (!open) {
            setFile(null)
            setError(null)
            return
        }
        let active = true
        setLoading(true)
        setError(null)
        fetchContractDocx(contractId)
            .then((result) => {
                if (active) setFile(result)
            })
            .catch((err) => {
                console.error("Error loading contract DOCX:", err)
                if (active) setError(err instanceof Error ? err.message : String(err))
            })
            .finally(() => {
                if (active) setLoading(false)
            })
        return () => { active = false }
    }, [open, contractId, reloadKey])

    // Dựng DOCX thành HTML ngay trên trình duyệt. Import động vì thư viện cần DOM (không chạy khi SSR).
    useEffect(() => {
        const container = containerRef.current
        if (!file || !container) return
        let active = true
        container.innerHTML = ""
        import("docx-preview")
            .then(({ renderAsync }) => {
                if (!active) return
                return renderAsync(file.blob, container, undefined, {
                    className: "docx",
                    inWrapper: true,
                    breakPages: true,
                    ignoreLastRenderedPageBreak: true,
                    renderHeaders: true,
                    renderFooters: true,
                    useBase64URL: true,
                })
            })
            .catch((err) => {
                console.error("Error rendering contract DOCX:", err)
                if (active) setError(vi ? "Không thể hiển thị file DOCX." : "Could not render the DOCX file.")
            })
        return () => {
            active = false
            container.innerHTML = ""
        }
    }, [file, vi])

    const handleDownload = () => {
        if (!file) return
        saveContractDocx(file)
        onDownloaded?.()
    }

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="w-[calc(100vw-2rem)] max-w-5xl sm:max-w-5xl h-[90vh] flex flex-col gap-4 p-4 sm:p-6">
                <DialogHeader>
                    <DialogTitle className="flex items-center gap-2">
                        <FileText className="h-5 w-5 text-blue-600" />
                        {vi ? "Xem trước hợp đồng" : "Contract preview"} #{contractId}
                    </DialogTitle>
                    <DialogDescription>
                        {vi
                            ? "Bản xem trước có thể khác đôi chút so với khi mở bằng Microsoft Word."
                            : "The preview may differ slightly from how Microsoft Word displays the file."}
                    </DialogDescription>
                </DialogHeader>

                <div className="relative flex-1 min-h-0 overflow-auto rounded-md border bg-gray-100">
                    {loading && (
                        <div className="absolute inset-0 flex items-center justify-center gap-2 text-sm text-gray-600">
                            <Loader2 className="h-4 w-4 animate-spin" />
                            {vi ? "Đang tải hợp đồng..." : "Loading contract..."}
                        </div>
                    )}
                    {error && !loading && (
                        <div className="absolute inset-0 flex flex-col items-center justify-center gap-3 p-4 text-center text-sm text-red-600">
                            <p>{vi ? "Không thể tải bản xem trước." : "Could not load the preview."}</p>
                            <p className="text-xs text-gray-500 break-all">{error}</p>
                            <Button variant="outline" size="sm" onClick={() => setReloadKey((key) => key + 1)}>
                                {vi ? "Thử lại" : "Retry"}
                            </Button>
                        </div>
                    )}
                    <div ref={containerRef} className={error ? "hidden" : undefined} />
                </div>

                <DialogFooter>
                    <Button variant="outline" onClick={() => onOpenChange(false)}>
                        {vi ? "Đóng" : "Close"}
                    </Button>
                    <Button onClick={handleDownload} disabled={!file || loading}>
                        <Download className="h-4 w-4 mr-2" />
                        {vi ? "Tải file DOCX" : "Download DOCX"}
                    </Button>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    )
}
