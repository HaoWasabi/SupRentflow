"use client"

import { useTaiKhoanStore } from "@/zustand/taikhoan-store";
import ChangePasswordForm from "./change-password-form";
import { profile } from "console";


export default function AccountInformationLayout() {
    const {taiKhoan} = useTaiKhoanStore();
    
    return (
        <div className="pt-8 pb-8 px-4 lg:px-6 min-w-0 flex flex-col gap-5">
            <div className="flex items-center justify-center">
                <ChangePasswordForm />
            </div>
        </div>
    )
}