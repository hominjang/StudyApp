import { invoke } from '@tauri-apps/api/core';
export type DeletePreview = {dataset_id:string;title:string;question_count:number;expected_hash:string};
export type DeleteRequest = {request_id:string;dataset_id:string;expected_hash:string};
export type DeleteResult = {dataset_id:string;files_removed:boolean};
export const previewDeleteMaterial=(datasetId:string)=>invoke<DeletePreview>('preview_delete_material',{datasetId});
export const deleteMaterial=(request:DeleteRequest)=>invoke<DeleteResult>('delete_material',{request});
