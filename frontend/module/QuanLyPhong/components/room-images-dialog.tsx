"use client"

/* eslint-disable @next/next/no-img-element -- ảnh từ Cloudinary đã được tối ưu qua URL biến đổi */

import { useCallback, useEffect, useRef, useState } from "react"
import { ChevronLeft, ChevronRight, ImagePlus, Loader2, Star, Trash2 } from "lucide-react"
import { Button } from "@/components/ui/button"
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@/components/ui/dialog"
import { useConfirm } from "@/components/confirm-dialog"
import { useLanguageStore } from "@/zustand/language-tranlator"
import { useCan } from "@/zustand/permission-store"
import {
    ROOM_IMAGE_ACCEPT,
    ROOM_IMAGE_MAX_BYTES,
    ROOM_IMAGE_MAX_COUNT,
    cloudinaryThumb,
    roomImageApi,
} from "../api/api-quan-ly-phong"
import type { RoomImage } from "../types/room-types"

interface RoomImagesDialogProps {
    roomId: number
    roomName: string
    open: boolean
    onOpenChange: (open: boolean) => void
    /** Gọi khi danh sách ảnh thay đổi để thẻ phòng cập nhật ảnh đại diện */
    onChanged?: () => void
    onError?: (message: string) => void
    onSuccess?: (message: string) => void
}

const ALLOWED_TYPES = ROOM_IMAGE_ACCEPT.split(",")

export default function RoomImagesDialog({
    roomId,
    roomName,
    open,
    onOpenChange,
    onChanged,
    onError,
    onSuccess,
}: RoomImagesDialogProps) {
    const { language } = useLanguageStore()
    const vi = language === "vi"
    const { confirm: askConfirm, ConfirmDialog } = useConfirm()
    const fileInputRef = useRef<HTMLInputElement>(null)
    const [images, setImages] = useState<RoomImage[]>([])
    const [loading, setLoading] = useState(false)
    const [busy, setBusy] = useState(false)
    const [uploadProgress, setUploadProgress] = useState<string | null>(null)
    const [selected, setSelected] = useState(0)
    // Tải lên / xóa / đặt ảnh đại diện đều cần rooms.update; xem ảnh chỉ cần rooms.read.
    const canUpdate = useCan("rooms.update")

    const reportError = useCallback(
        (err: unknown) => onError?.(err instanceof Error ? err.message : String(err)),
        [onError],
    )

    useEffect(() => {
        if (!open) return
        let active = true
        setLoading(true)
        setSelected(0)
        roomImageApi
            .list(roomId)
            .then((items) => {
                if (active) setImages(items)
            })
            .catch((err) => {
                if (active) reportError(err)
            })
            .finally(() => {
                if (active) setLoading(false)
            })
        return () => {
            active = false
        }
    }, [open, roomId, reportError])

    const applyImages = (next: RoomImage[]) => {
        setImages(next)
        setSelected((i) => Math.min(i, Math.max(next.length - 1, 0)))
        onChanged?.()
    }

    const handleFiles = async (fileList: FileList | null) => {
        const files = Array.from(fileList ?? [])
        if (fileInputRef.current) fileInputRef.current.value = ""
        if (files.length === 0) return

        const remaining = ROOM_IMAGE_MAX_COUNT - images.length
        if (files.length > remaining) {
            onError?.(
                vi
                    ? `Mỗi phòng tối đa ${ROOM_IMAGE_MAX_COUNT} ảnh. Chỉ còn thêm được ${Math.max(remaining, 0)} ảnh.`
                    : `Max ${ROOM_IMAGE_MAX_COUNT} images per room. You can add ${Math.max(remaining, 0)} more.`,
            )
            return
        }
        // Kiểm tra trước ở trình duyệt; backend vẫn kiểm tra lại bằng nội dung file.
        const invalid = files.find((f) => !ALLOWED_TYPES.includes(f.type) || f.size > ROOM_IMAGE_MAX_BYTES)
        if (invalid) {
            onError?.(
                vi
                    ? `Ảnh "${invalid.name}" phải là JPG, PNG, WEBP hoặc GIF và không quá ${ROOM_IMAGE_MAX_BYTES / 1024 / 1024} MB.`
                    : `"${invalid.name}" must be JPG, PNG, WEBP or GIF and at most ${ROOM_IMAGE_MAX_BYTES / 1024 / 1024} MB.`,
            )
            return
        }

        setBusy(true)
        let uploaded = 0
        try {
            for (const [index, file] of files.entries()) {
                setUploadProgress(vi ? `Đang tải ${index + 1}/${files.length}...` : `Uploading ${index + 1}/${files.length}...`)
                const next = await roomImageApi.upload(roomId, file)
                uploaded += 1
                setImages(next)
            }
            onSuccess?.(vi ? `Đã tải lên ${uploaded} ảnh` : `Uploaded ${uploaded} image(s)`)
        } catch (err) {
            reportError(err)
        } finally {
            if (uploaded > 0) onChanged?.()
            setUploadProgress(null)
            setBusy(false)
        }
    }

    const handleSetCover = async (image: RoomImage) => {
        setBusy(true)
        try {
            applyImages(await roomImageApi.setCover(roomId, image.maHinhAnh))
            setSelected(0)
        } catch (err) {
            reportError(err)
        } finally {
            setBusy(false)
        }
    }

    const handleDelete = async (image: RoomImage) => {
        const ok = await askConfirm({
            message: vi ? "Xóa ảnh này khỏi phòng?" : "Delete this image?",
            destructive: true,
        })
        if (!ok) return
        setBusy(true)
        try {
            applyImages(await roomImageApi.remove(roomId, image.maHinhAnh))
        } catch (err) {
            reportError(err)
        } finally {
            setBusy(false)
        }
    }

    const current = images[selected]

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="w-[calc(100vw-2rem)] max-w-4xl sm:max-w-4xl max-h-[90vh] overflow-y-auto">
                <DialogHeader>
                    <DialogTitle>{vi ? `Hình ảnh phòng ${roomName}` : `Room ${roomName} images`}</DialogTitle>
                    <DialogDescription>
                        {vi
                            ? `Tối đa ${ROOM_IMAGE_MAX_COUNT} ảnh, mỗi ảnh không quá ${ROOM_IMAGE_MAX_BYTES / 1024 / 1024} MB. Ảnh có ngôi sao là ảnh đại diện.`
                            : `Up to ${ROOM_IMAGE_MAX_COUNT} images, ${ROOM_IMAGE_MAX_BYTES / 1024 / 1024} MB each. The starred image is the cover.`}
                    </DialogDescription>
                </DialogHeader>

                {loading ? (
                    <div className="flex items-center justify-center gap-2 py-16 text-sm text-gray-500">
                        <Loader2 className="h-4 w-4 animate-spin" />
                        {vi ? "Đang tải ảnh..." : "Loading images..."}
                    </div>
                ) : images.length === 0 ? (
                    <div className="flex flex-col items-center justify-center gap-2 rounded-lg border border-dashed py-16 text-sm text-gray-500">
                        <ImagePlus className="h-8 w-8 text-gray-400" />
                        {vi ? "Phòng chưa có ảnh nào." : "No images yet."}
                    </div>
                ) : (
                    <div className="space-y-3">
                        {current && (
                            <div className="relative overflow-hidden rounded-lg bg-gray-100">
                                <img
                                    src={cloudinaryThumb(current.duongDan, 1200, 800)}
                                    alt={vi ? `Ảnh ${selected + 1} của phòng ${roomName}` : `Image ${selected + 1} of room ${roomName}`}
                                    className="mx-auto max-h-[50vh] w-full object-contain"
                                />
                                {images.length > 1 && (
                                    <>
                                        <Button
                                            type="button"
                                            size="icon"
                                            variant="secondary"
                                            className="absolute left-2 top-1/2 -translate-y-1/2"
                                            onClick={() => setSelected((i) => (i - 1 + images.length) % images.length)}
                                            aria-label={vi ? "Ảnh trước" : "Previous image"}
                                        >
                                            <ChevronLeft className="h-4 w-4" />
                                        </Button>
                                        <Button
                                            type="button"
                                            size="icon"
                                            variant="secondary"
                                            className="absolute right-2 top-1/2 -translate-y-1/2"
                                            onClick={() => setSelected((i) => (i + 1) % images.length)}
                                            aria-label={vi ? "Ảnh sau" : "Next image"}
                                        >
                                            <ChevronRight className="h-4 w-4" />
                                        </Button>
                                    </>
                                )}
                                {canUpdate && (
                                    <div className="absolute bottom-2 right-2 flex gap-2">
                                        {!current.laAnhDaiDien && (
                                            <Button type="button" size="sm" variant="secondary" disabled={busy} onClick={() => handleSetCover(current)}>
                                                <Star className="h-4 w-4 mr-1" />
                                                {vi ? "Đặt làm ảnh đại diện" : "Set as cover"}
                                            </Button>
                                        )}
                                        <Button type="button" size="sm" variant="destructive" disabled={busy} onClick={() => handleDelete(current)}>
                                            <Trash2 className="h-4 w-4 mr-1" />
                                            {vi ? "Xóa" : "Delete"}
                                        </Button>
                                    </div>
                                )}
                            </div>
                        )}
                        <div className="grid grid-cols-4 sm:grid-cols-5 gap-2">
                            {images.map((image, index) => (
                                <button
                                    key={image.maHinhAnh}
                                    type="button"
                                    onClick={() => setSelected(index)}
                                    className={`relative overflow-hidden rounded-md border-2 ${index === selected ? "border-indigo-500" : "border-transparent"}`}
                                    aria-label={vi ? `Xem ảnh ${index + 1}` : `View image ${index + 1}`}
                                >
                                    <img
                                        src={cloudinaryThumb(image.duongDan, 240, 160)}
                                        alt=""
                                        className="aspect-[3/2] w-full object-cover"
                                        loading="lazy"
                                    />
                                    {image.laAnhDaiDien && (
                                        <Star className="absolute left-1 top-1 h-4 w-4 fill-yellow-400 text-yellow-500" aria-label={vi ? "Ảnh đại diện" : "Cover"} />
                                    )}
                                </button>
                            ))}
                        </div>
                    </div>
                )}

                <DialogFooter className="items-center gap-2">
                    {uploadProgress && <span className="text-sm text-gray-500 mr-auto">{uploadProgress}</span>}
                    {canUpdate && (
                        <input
                            ref={fileInputRef}
                            type="file"
                            accept={ROOM_IMAGE_ACCEPT}
                            multiple
                            className="hidden"
                            onChange={(e) => void handleFiles(e.target.files)}
                        />
                    )}
                    <Button type="button" variant="outline" onClick={() => onOpenChange(false)}>
                        {vi ? "Đóng" : "Close"}
                    </Button>
                    {canUpdate && (
                        <Button
                            type="button"
                            disabled={busy || loading || images.length >= ROOM_IMAGE_MAX_COUNT}
                            onClick={() => fileInputRef.current?.click()}
                        >
                            {busy ? <Loader2 className="h-4 w-4 mr-2 animate-spin" /> : <ImagePlus className="h-4 w-4 mr-2" />}
                            {vi ? "Thêm ảnh" : "Add images"}
                        </Button>
                    )}
                </DialogFooter>
                <ConfirmDialog />
            </DialogContent>
        </Dialog>
    )
}
